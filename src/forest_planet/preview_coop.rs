//! E249 Forest preview session backend, local-only by default with an explicit
//! trusted private-LAN scope. Reuses the versioned Forest wire codec/replica;
//! no legacy transport, tunnel, Internet-safe encryption or external service.
//! Native systems must supply *trusted* host-side
//! visible contact/pose/equipment. Guest requests never set those.
use super::{
    preview_economy::{ForestEconomy, ForestHeatEffect, HeatPulse},
    preview_persistence::{self, LoadedPreview},
    replica::{
        AuthorizedThaw, CommandId, FrostGuest, FrostHost, GuestResult, HostResult, ReplicaDelta,
        ReplicaError, ReplicaSnapshot, WorldIdentity,
    },
    save::{ForestSave, ForestWallet, ForestWorldIdentity},
    thaw::{BeforeTiles, FrostSurface, FrostTileKey},
    transport::{
        self, GuestHeatIntent, GuestMovementIntent, GuestRequest, HostHeatGrant, HostPacket,
        HostPoseSnapshot, ObjectHostPacket, ObjectWireDelta, ObjectWireSnapshot, SessionBinding,
        FleetPoseFrame,FleetWireLimits,GuestFleetLane,HostFleetLane,
        ActionHint,GuestActionRequest,ActionRay,ActionContact,ActionDenial,ActionOutcome,GuestActionDecision,HostActionReply,
        GuestEquipment,EquipmentOrderKind,EquipmentOrder,EquipmentDenial,EquipmentOrderOutcome,EquipmentOrderResult,
        EquipmentOffer,EquipmentSnapshot,GuestEquipmentRequest,EquipmentActionOutcome,EquipmentActionDecision,HostEquipmentReply,
        EquipmentWireMode,ConfiguredLifecycle,ConfiguredLifecyclePhase,ConfiguredClock,
        RemoteHostBreath,RemoteHostBreathRequest,RemoteHostBreathReply,
        RemoteHostToolsRequest,RemoteHostToolsReply,RemoteHostToolsFrame,RemoteHostToolStamp,RemoteHostToolEquipment,
        RemoteHostToolEvent,RemoteHostConfiguredLaunch,REMOTE_TOOLS_EVENT_SLOTS,
        EQUIPMENT_COUNT,DIRECT_COUNT,EQUIPMENT_IDS,
    },
};
use crate::global_world_time::WorldTimeSnapshot;
use crate::transport::global_paged_replica::{self as paging,PagedFrame,VerifiedPagedFrame,PagedKind,PagedLane,PagedTransfer,PagedReplicaSender,PagedReplicaReceiver,PagedReplicaCompleted,PagedFrostSeal};
const PAGED_CATCHUP_BYTES:usize=8*1024*1024;
const PAGED_AUX_QUEUE:usize=4;
fn same_cut(a:PagedTransfer,b:PagedTransfer)->bool{a.binding==b.binding&&a.transfer_id==b.transfer_id&&a.base_sequence==b.base_sequence&&a.source_sequence==b.source_sequence}
fn paged_object_delta_binding(bytes:&[u8],binding:SessionBinding)->bool{
    bytes.starts_with(b"FRPODL01")&&bytes.len()>=88&&bytes.len()<=paging::PAGED_FRAME_MAX
        && [binding.world.epoch,binding.world.profile,binding.peer,binding.session].into_iter().enumerate()
            .all(|(i,n)|bytes[8+i*8..16+i*8]==n.to_le_bytes())
}
struct PagedHostTransfer{sender:PagedReplicaSender,aux_released:bool,catchup:VecDeque<(u64,Vec<u8>)>,bytes:usize,overflow:bool,delivered:u64,last_send:Option<Instant>}

use bevy::{math::DVec3, prelude::Resource};
use std::{
    collections::VecDeque, fmt, io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread,
    time::{Duration,Instant},
};
use tungstenite::{Error as WsError, Message, WebSocket, protocol::WebSocketConfig};

pub const HOST_PEER: u64 = 1;
pub const GUEST_PEER: u64 = 2;
const AUTH_MAGIC: [u8; 8] = *b"FSTJOIN1";
const AUTH_BYTES: usize = 8 + 16 + 16;
const QUEUE_MESSAGES: usize = 80; // one 64-packet replica recovery + control
const QUEUE_BYTES: usize = transport::MAX_FOREST_WIRE_BYTES + (1 << 20);
const MAX_POLL_EVENTS: usize = 12;
const MAX_MOVEMENT_IN_FLIGHT: u64 = 4;
const POSE_INTERVAL_S: f64 = 0.10;
const MAX_POLL_BYTES: usize = 4 << 20;
// Presentation/network throttle only; never drives simulation or world phase.
const STORY_INTERVAL:Duration=Duration::from_secs(2);
const INDUSTRY_VIEW_INTERVAL:Duration=Duration::from_millis(500);
const ACTION_REPLY_SLOTS:usize=8;
const ACTION_PROOF_SLOTS:usize=16;
const CONFIGURED_REPLY_PROOFS:usize=64; // existing owner's bounded outstanding effects
const CONFIGURED_CLOCK_INTERVAL:Duration=Duration::from_millis(100);
const ACTION_PROOF_AGE:Duration=Duration::from_millis(650);
const ACTION_SUBSCRIBE_INTERVAL:Duration=Duration::from_secs(1);
const IO_TICK: Duration = Duration::from_millis(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
// Server-state freshness and hint agreement are fail-closed protocol guards,
// not heat strength, reach or economy balance parameters.
const MAX_AIM_AGE_S: f64 = 0.35;
const MAX_HINT_ERROR_M: f64 = 0.08;
const TIME_EPS: f64 = 1e-10;

fn unit(p: DVec3) -> bool {
    p.is_finite() && (p.length_squared() - 1.0).abs() <= 1e-6
}
fn area_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && a >= 0.0
        && b >= 0.0
        && (a - b).abs() <= (a.abs().max(b.abs()) * 2e-12).clamp(1e-10, 1e-4)
}
fn error(e: impl fmt::Display) -> String {
    e.to_string()
}
fn replica_error(e: ReplicaError) -> String {
    format!("Forest replica: {e:?}")
}
/// Transport availability policy, NEVER an authentication or encryption flag.
/// TrustedLan uses plain WebSockets only on explicitly selected RFC1918 IPv4
/// interfaces. The operator must trust that LAN and exchange tokens privately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransportScope {
    #[default]
    LocalOnly,
    TrustedLan,
}
impl TransportScope {
    pub fn from_label(value: &str) -> Result<Self, String> {
        match value {
            "local" => Ok(Self::LocalOnly),
            "trusted-lan" => Ok(Self::TrustedLan),
            _ => Err("Forest network scope must be local or trusted-lan".into()),
        }
    }
    pub fn label(self) -> &'static str {
        match self { Self::LocalOnly => "local", Self::TrustedLan => "trusted-lan" }
    }
    fn private_v4(ip: Ipv4Addr) -> bool {
        let [a,b,_,_] = ip.octets();
        a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168)
    }
    pub fn validate_bind(self, address: SocketAddrV4) -> Result<(), String> {
        match self {
            Self::LocalOnly if *address.ip()==Ipv4Addr::LOCALHOST => Ok(()),
            Self::TrustedLan if Self::private_v4(*address.ip()) => Ok(()),
            Self::LocalOnly => Err("Forest preview accepts only explicit 127.0.0.1 endpoints".into()),
            Self::TrustedLan => Err("Trusted LAN requires an explicit RFC1918 IPv4 interface".into()),
        }
    }
    pub fn validate_join(self, address: SocketAddrV4) -> Result<(), String> {
        self.validate_bind(address)?;
        if address.port()==0 { return Err("Forest join endpoint needs an actual port".into()); }
        Ok(())
    }
    fn peer_allowed(self, address: SocketAddr) -> bool {
        match address {
            SocketAddr::V4(a) => match self {
                Self::LocalOnly => a.ip().is_loopback(),
                Self::TrustedLan => Self::private_v4(*a.ip()),
            },
            SocketAddr::V6(_) => false,
        }
    }
    fn validate_socket(self, stream: &TcpStream, endpoint: SocketAddrV4, host: bool) -> Result<(), String> {
        self.validate_join(endpoint)?;
        let local=stream.local_addr().map_err(error)?;
        let peer=stream.peer_addr().map_err(error)?;
        let (actual,other)=if host {(local,peer)} else {(peer,local)};
        if actual != SocketAddr::V4(endpoint) || !self.peer_allowed(other) {
            return Err("Forest connected socket outside explicit transport scope".into());
        }
        Ok(())
    }
}

/// Private capability from the explicitly started host. Do not log or put
/// the token into public game UI/chat logs. Plain trusted-LAN transport does
/// not protect a bearer token against network observers.
#[derive(Clone, Copy)]
pub struct JoinTicket {
    pub address: SocketAddrV4,
    pub world: WorldIdentity,
    scope: TransportScope,
    token: [u8; 16],
}
impl fmt::Debug for JoinTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinTicket")
            .field("address", &self.address)
            .field("world", &self.world)
            .field("scope", &self.scope)
            .field("token", &"<private>")
            .finish()
    }
}
impl JoinTicket {
    pub fn from_hex(
        address: SocketAddrV4,
        world: WorldIdentity,
        hex: &str,
    ) -> Result<Self, String> {
        Self::from_hex_scoped(address, world, hex, TransportScope::LocalOnly)
    }
    pub fn from_hex_scoped(
        address: SocketAddrV4, world: WorldIdentity, hex: &str, scope: TransportScope,
    ) -> Result<Self, String> {
        scope.validate_join(address)?;
        SessionBinding::new(world, GUEST_PEER, 1).map_err(error)?;
        if hex.len() != 32 || !hex.as_bytes().iter().all(u8::is_ascii_hexdigit) {
            return Err("invalid private Forest join token".into());
        }
        let mut token = [0; 16];
        for (i, byte) in token.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
                .map_err(|_| "invalid private Forest join token")?;
        }
        Ok(Self {
            address,
            world,
            scope,
            token,
        })
    }
    pub fn scope(self) -> TransportScope { self.scope }
    pub fn token_hex(self) -> String {
        self.token.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn auth(self) -> Vec<u8> {
        let mut b = Vec::with_capacity(AUTH_BYTES);
        b.extend(AUTH_MAGIC);
        b.extend(self.token);
        b.extend(self.world.epoch.to_le_bytes());
        b.extend(self.world.profile.to_le_bytes());
        b
    }
    fn matches(self, bytes: &[u8]) -> bool {
        let expected = self.auth();
        bytes.len() == expected.len()
            && bytes
                .iter()
                .zip(expected)
                .fold(0u8, |acc, (a, b)| acc | (*a ^ b))
                == 0
    }
}
pub fn fresh_world(profile: u64) -> Result<WorldIdentity, String> {
    if profile == 0 {
        return Err("Forest world profile must be nonzero".into());
    }
    loop {
        let mut raw = [0; 8];
        getrandom::fill(&mut raw).map_err(error)?;
        let epoch = u64::from_le_bytes(raw);
        if epoch != 0 {
            return Ok(WorldIdentity { epoch, profile });
        }
    }
}

/// Byte-accounted bounded queue. Dropping a frame (processed, disconnected or
/// rejected) immediately releases its reservation. Worker queue overflow is a
/// connection failure, never an invisible dropped paid delta.
struct Budget {
    used: AtomicUsize,
}
impl Budget {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            used: AtomicUsize::new(0),
        })
    }
    fn reserve(self: &Arc<Self>, bytes: Vec<u8>) -> Result<Charged, String> {
        let size = bytes.len();
        self.used
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                n.checked_add(size).filter(|v| *v <= QUEUE_BYTES)
            })
            .map_err(|_| "Forest wire byte queue full")?;
        Ok(Charged {
            bytes,
            budget: self.clone(),
            size,
        })
    }
}
struct Charged {
    bytes: Vec<u8>,
    budget: Arc<Budget>,
    size: usize,
}
impl Drop for Charged {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.size, Ordering::AcqRel);
    }
}
struct Outgoing {
    connection: u64,
    frame: Charged,
}
#[derive(Default)]
struct OutgoingAdmission{active:Option<u64>,retired_through:u64}
enum NetEvent {
    Connected(u64),
    Packet(u64, Charged),
    Closed(u64, String),
    Fault(String),
}
struct Link {
    local_events:Option<Mutex<VecDeque<NetEvent>>>,
    tx: SyncSender<Outgoing>,
    pose_tx: SyncSender<Outgoing>,
    pose_budget: Arc<Budget>,
    status_tx: SyncSender<Outgoing>,
    status_budget: Arc<Budget>,
    story_tx:SyncSender<Outgoing>,
    story_budget:Arc<Budget>,
    action_tx:SyncSender<Outgoing>,
    action_budget:Arc<Budget>,
    action_inbound_rx:Mutex<Receiver<NetEvent>>,
    // V11 optional observation has its own single slot; never displace a
    // V8-V10 decision, story snapshot or canonical Frost packet.
    breath_tx:SyncSender<Outgoing>,
    breath_budget:Arc<Budget>,
    breath_inbound_rx:Mutex<Receiver<NetEvent>>,
    tools_tx:SyncSender<Outgoing>,tools_budget:Arc<Budget>,tools_inbound_rx:Mutex<Receiver<NetEvent>>,
    rx: Mutex<Receiver<NetEvent>>,
    // One terminal event for the actual socket, independent of data slots.
    // Host accepts no next socket until the main owner has dequeued it.
    terminal:Arc<Mutex<Option<NetEvent>>>,
    outgoing_admission:Arc<Mutex<OutgoingAdmission>>,
    story_inbound_rx:Mutex<Receiver<NetEvent>>,
    industry_view_tx:SyncSender<Outgoing>,
    industry_view_budget:Arc<Budget>,
    industry_view_inbound_rx:Mutex<Receiver<NetEvent>>,
    dynamic_tx:SyncSender<Outgoing>,dynamic_budget:Arc<Budget>,dynamic_inbound_rx:Mutex<Receiver<NetEvent>>,
    outbound: Arc<Budget>,
    stop: Arc<AtomicBool>,
    disconnect: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
}
struct Worker {
    tx: SyncSender<NetEvent>,
    terminal:Arc<Mutex<Option<NetEvent>>>,
    outgoing_admission:Arc<Mutex<OutgoingAdmission>>,
    rx: Receiver<Outgoing>,
    pose_rx: Receiver<Outgoing>,
    status_rx: Receiver<Outgoing>,
    story_rx:Receiver<Outgoing>,
    action_rx:Receiver<Outgoing>,
    action_inbound_tx:SyncSender<NetEvent>,
    action_inbound_budget:Arc<Budget>,
    breath_rx:Receiver<Outgoing>,
    breath_inbound_tx:SyncSender<NetEvent>,
    breath_inbound_budget:Arc<Budget>,
    tools_rx:Receiver<Outgoing>,tools_inbound_tx:SyncSender<NetEvent>,tools_inbound_budget:Arc<Budget>,
    inbound: Arc<Budget>,
    story_inbound_tx:SyncSender<NetEvent>,
    story_inbound_budget:Arc<Budget>,
    industry_view_rx:Receiver<Outgoing>,
    industry_view_inbound_tx:SyncSender<NetEvent>,
    industry_view_inbound_budget:Arc<Budget>,
    dynamic_rx:Receiver<Outgoing>,dynamic_inbound_tx:SyncSender<NetEvent>,dynamic_inbound_budget:Arc<Budget>,
    stop: Arc<AtomicBool>,
    disconnect: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
fn link_pair() -> (Link, Worker) {
    let (to_worker, from_main) = mpsc::sync_channel(QUEUE_MESSAGES);
    let (pose_tx, pose_rx) = mpsc::sync_channel(1);
    let (status_tx, status_rx) = mpsc::sync_channel(1);
    let (story_tx,story_rx)=mpsc::sync_channel(1);
    let (action_tx,action_rx)=mpsc::sync_channel(ACTION_REPLY_SLOTS);
    let (action_inbound_tx,action_inbound_rx)=mpsc::sync_channel(ACTION_REPLY_SLOTS);
    let (breath_tx,breath_rx)=mpsc::sync_channel(1);
    let (breath_inbound_tx,breath_inbound_rx)=mpsc::sync_channel(1);
    let (tools_tx,tools_rx)=mpsc::sync_channel(1);
    let (tools_inbound_tx,tools_inbound_rx)=mpsc::sync_channel(1);
    let (to_main, from_worker) = mpsc::sync_channel(QUEUE_MESSAGES);
    let terminal=Arc::new(Mutex::new(None));
    let outgoing_admission=Arc::new(Mutex::new(OutgoingAdmission::default()));
    let (story_inbound_tx,story_inbound_rx)=mpsc::sync_channel(1);
    let (industry_view_tx,industry_view_rx)=mpsc::sync_channel(1);
    let (industry_view_inbound_tx,industry_view_inbound_rx)=mpsc::sync_channel(1);
    let (dynamic_tx,dynamic_rx)=mpsc::sync_channel(1);let (dynamic_inbound_tx,dynamic_inbound_rx)=mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let disconnect = Arc::new(AtomicU64::new(0));
    let running = Arc::new(AtomicBool::new(true));
    (
        Link {
            local_events:None,
            tx: to_worker,
            pose_tx,
            pose_budget: Budget::new(),
            status_tx,
            status_budget: Budget::new(),
            story_tx,story_budget:Budget::new(),
            action_tx,action_budget:Budget::new(),action_inbound_rx:Mutex::new(action_inbound_rx),
            breath_tx,breath_budget:Budget::new(),breath_inbound_rx:Mutex::new(breath_inbound_rx),
            tools_tx,tools_budget:Budget::new(),tools_inbound_rx:Mutex::new(tools_inbound_rx),
            rx: Mutex::new(from_worker),
            terminal:terminal.clone(),outgoing_admission:outgoing_admission.clone(),
            story_inbound_rx:Mutex::new(story_inbound_rx),
            industry_view_tx,industry_view_budget:Budget::new(),
            industry_view_inbound_rx:Mutex::new(industry_view_inbound_rx),
            dynamic_tx,dynamic_budget:Budget::new(),dynamic_inbound_rx:Mutex::new(dynamic_inbound_rx),
            outbound: Budget::new(),
            stop: stop.clone(),
            disconnect: disconnect.clone(),
            running: running.clone(),
        },
        Worker {
            tx: to_main,
            terminal,outgoing_admission,
            rx: from_main,
            pose_rx,
            status_rx,story_rx,
            action_rx,action_inbound_tx,action_inbound_budget:Budget::new(),
            breath_rx,breath_inbound_tx,breath_inbound_budget:Budget::new(),
            tools_rx,tools_inbound_tx,tools_inbound_budget:Budget::new(),
            inbound: Budget::new(),
            story_inbound_tx,story_inbound_budget:Budget::new(),
            industry_view_rx,industry_view_inbound_tx,industry_view_inbound_budget:Budget::new(),
            dynamic_rx,dynamic_inbound_tx,dynamic_inbound_budget:Budget::new(),
            stop,
            disconnect,
            running,
        },
    )
}
impl Link {
    fn local_only()->Self{let(mut link,worker)=link_pair();drop(worker);link.running.store(true,Ordering::Release);
        link.local_events=Some(Mutex::new(VecDeque::new()));link}
    fn local_selected(&self)->bool{self.local_events.is_some()}
    fn local_queue(&self,event:NetEvent)->Result<(),String>{
        let mut q=self.local_events.as_ref().ok_or("not a local split endpoint")?.lock().map_err(error)?;
        if q.len()>=16{return Err("local partner input queue full".into());}q.push_back(event);Ok(())
    }
    fn local_packet(&self,connection:u64,bytes:Vec<u8>)->Result<(),String>{
        if bytes.len()>1024{return Err("local partner input exceeded bounded message".into());}
        let frame=self.outbound.reserve(bytes)?;self.local_queue(NetEvent::Packet(connection,frame))
    }
    fn local_idle(&self)->bool{self.local_events.as_ref().is_some_and(|q|q.lock().is_ok_and(|q|q.is_empty()))}
    // Keep the generation lock through the actual reservation and enqueue.
    // A terminal take revokes old writers before its mailbox becomes empty;
    // the worker drains under the same lock before another authentication.
    fn outgoing_guard(&self,connection:u64)->Option<std::sync::MutexGuard<'_,OutgoingAdmission>>{
        let guard=self.outgoing_admission.lock().ok()?;
        (guard.active==Some(connection)&&connection>guard.retired_through).then_some(guard)
    }
    fn note_outgoing_event(&self,event:NetEvent)->NetEvent{
        let Ok(mut gate)=self.outgoing_admission.lock()else{return NetEvent::Fault("Forest outgoing admission lock failed".into());};
        match &event{
            NetEvent::Connected(id) if *id>gate.retired_through&&gate.active.is_none()=>gate.active=Some(*id),
            NetEvent::Connected(_)=>return NetEvent::Fault("Forest overlapping/stale outgoing connection admission".into()),
            NetEvent::Closed(id, _) if gate.active.is_none_or(|active|active==*id)&&*id>gate.retired_through=>{
                gate.active=None;gate.retired_through=*id;
            },
            NetEvent::Closed(..)=>return NetEvent::Fault("Forest foreign outgoing retirement".into()),
            NetEvent::Fault(_)=>gate.active=None,
            NetEvent::Packet(..)=>{},
        }
        event
    }
    fn send(&self, connection: u64, bytes: Vec<u8>) -> Result<(), String> {
        if self.local_selected(){return if connection>0{Ok(())}else{Err("foreign local split connection".into())};}
        let _admission=self.outgoing_guard(connection).ok_or("Forest outgoing socket is not the admitted generation")?;
        let result = self.outbound.reserve(bytes).and_then(|frame| {
            self.tx
                .try_send(Outgoing { connection, frame })
                .map_err(|_| "Forest outgoing queue unavailable/full".into())
        });
        if result.is_err() {
            self.close(connection);
        }
        result
    }
    /// Paged stop-and-wait retains exact pending bytes across temporary
    /// reliable queue congestion; no optional/coalescing transport lane.
    fn try_send_paged_reliable(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return false;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        self.outbound.reserve(bytes).ok().is_some_and(|frame|self.tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn try_send_action_subscription(&self,connection:u64,bytes:Vec<u8>)->bool{
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        bytes.len()<=transport::MAX_ACTION_GUEST_WIRE_BYTES&&self.outbound.reserve(bytes).ok().is_some_and(|frame|
            self.tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn try_send_equipment_read(&self,connection:u64,bytes:Vec<u8>)->bool{
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        bytes.len()<=transport::MAX_EQUIPMENT_GUEST_WIRE_BYTES&&self.outbound.reserve(bytes).ok().is_some_and(|frame|
            self.tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    /// Optional presentation does not displace/close an already queued paid
    /// frost frame. No sequence is consumed if this bounded enqueue is full.
    fn try_send_presentation(&self, connection: u64, bytes: Vec<u8>) -> bool {
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        self.pose_budget.reserve(bytes).ok().is_some_and(|frame| {
            self.pose_tx
                .try_send(Outgoing { connection, frame })
                .is_ok()
        })
    }
    /// Separate one-slot tiny status reservation. This never borrows a paid
    /// queue slot or the pose reservation, even when both are eligible in a
    /// slow frame. Caller retries a newer confirmed snapshot on backpressure.
    fn try_send_status(&self, connection: u64, bytes: Vec<u8>) -> bool {
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        self.status_budget.reserve(bytes).ok().is_some_and(|frame| {
            self.status_tx.try_send(Outgoing {connection,frame}).is_ok()
        })
    }
    /// Optional story neither occupies/evicts a paid slot nor closes the
    /// socket on congestion. A full slot is retried at a bounded interval.
    fn try_send_story(&self,connection:u64,bytes:Vec<u8>)->bool {
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        bytes.len()<=transport::MAX_STORY_PACKET_BYTES&&self.story_budget.reserve(bytes).ok().is_some_and(|frame|
            self.story_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    /// Optional tiny host replies only. A full lane drops the presentation
    /// witness, never a paid command or delta. Requests use reliable send.
    fn try_send_action_reply(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        ((transport::is_action_reply(&bytes)&&bytes.len()<=transport::MAX_ACTION_HOST_WIRE_BYTES)
            ||(transport::is_equipment_reply(&bytes)&&bytes.len()<=transport::MAX_EQUIPMENT_HOST_WIRE_BYTES))
            &&self.action_budget.reserve(bytes).ok().is_some_and(|frame|
                self.action_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn try_send_remote_breath(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        transport::remote_host_breath_frame_size_ok(&bytes)&&self.breath_budget.reserve(bytes).ok().is_some_and(|frame|
            self.breath_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn try_send_remote_tools(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        transport::remote_host_tools_frame_size_ok(&bytes)&&self.tools_budget.reserve(bytes).ok().is_some_and(|frame|
            self.tools_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn try_send_industry_view(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        transport::industry_view_frame_size_ok(&bytes)
            &&self.industry_view_budget.reserve(bytes).ok().is_some_and(|frame|
                self.industry_view_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn close(&self, connection: u64) {
        self.disconnect.store(connection, Ordering::Release);
    }
    fn try_send_hd_dynamic(&self,connection:u64,bytes:Vec<u8>)->bool{
        if self.local_selected(){return connection>0;}
        let Some(_admission)=self.outgoing_guard(connection)else{return false;};
        transport::is_hd_combined_dynamic_observation(&bytes)&&self.dynamic_budget.reserve(bytes).ok().is_some_and(|frame|
            self.dynamic_tx.try_send(Outgoing{connection,frame}).is_ok())
    }
    fn event(&self) -> Option<NetEvent> {
        if let Some(q)=self.local_events.as_ref(){return q.lock().ok()?.pop_front();}
        // Never allow an optional story frame to consume a reliable inbound
        // slot or precede a buffered authoritative delta/connection event.
        {
            // Holding this lock during the final data-queue check prevents a
            // producer from publishing Closed between an empty check and
            // the take. If terminal exists, all earlier reliable sends have
            // completed and no later Connected is yet allowed.
            let mut terminal=self.terminal.lock().ok()?;
            if let Ok(event)=self.rx.lock().ok()?.try_recv(){return Some(self.note_outgoing_event(event));}
            // Revoke the retired generation under the outgoing lock while
            // still holding the terminal lock. Worker cannot pass its wait
            // until no old enqueue can race the subsequent drain.
            if let Some(event)=terminal.take(){return Some(self.note_outgoing_event(event));}
        }
        if let Ok(event)=self.action_inbound_rx.lock().ok()?.try_recv(){return Some(event);}
        if let Ok(event)=self.story_inbound_rx.lock().ok()?.try_recv(){return Some(event);}
        if let Ok(event)=self.breath_inbound_rx.lock().ok()?.try_recv(){return Some(event);}
        if let Ok(event)=self.tools_inbound_rx.lock().ok()?.try_recv(){return Some(event);}
        if let Ok(event)=self.industry_view_inbound_rx.lock().ok()?.try_recv(){return Some(event);}
        self.dynamic_inbound_rx.lock().ok()?.try_recv().ok()
    }
    fn alive(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
}
impl Worker {
    /// Routing hint only, after the socket's existing authentication. The
    /// main owner still checks exact binding, direction and canonical bytes.
    /// Reject oversize before clone, and drop full optional inbound slot
    /// without touching the reliable byte/message budget or stopping worker.
    fn try_story_event(&self,connection:u64,bytes:&[u8])->bool{
        let valid_size=if transport::is_story_request(bytes){
            // Fixed FSTNET01 header (52) + canonical one-byte V7 request.
            bytes.len()==53
        }else{transport::is_any_story_host_frame(bytes)&&bytes.len()<=transport::MAX_STORY_PACKET_BYTES};
        if !valid_size{return false;}
        self.story_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
            self.story_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn try_action_reply_event(&self,connection:u64,bytes:&[u8])->bool{
        ((transport::is_action_reply(bytes)&&bytes.len()<=transport::MAX_ACTION_HOST_WIRE_BYTES)
            ||(transport::is_equipment_reply(bytes)&&bytes.len()<=transport::MAX_EQUIPMENT_HOST_WIRE_BYTES))
            &&self.action_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
                self.action_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn try_remote_breath_event(&self,connection:u64,bytes:&[u8])->bool{
        transport::remote_host_breath_frame_size_ok(bytes)
            &&self.breath_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
                self.breath_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn try_remote_tools_event(&self,connection:u64,bytes:&[u8])->bool{
        transport::remote_host_tools_frame_size_ok(bytes)
            &&self.tools_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
                self.tools_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn try_industry_view_event(&self,connection:u64,bytes:&[u8])->bool{
        transport::industry_view_frame_size_ok(bytes)
            &&self.industry_view_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
                self.industry_view_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn try_hd_dynamic_event(&self,connection:u64,bytes:&[u8])->bool{
        transport::is_hd_combined_dynamic_observation(bytes)&&self.dynamic_inbound_budget.reserve(bytes.to_vec()).ok().is_some_and(|frame|
            self.dynamic_inbound_tx.try_send(NetEvent::Packet(connection,frame)).is_ok())
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    fn event(&self, event: NetEvent) -> Result<(), String> {
        match self.tx.try_send(event){
            Ok(())=>Ok(()),
            // No frame was admitted by the main owner. End this connection;
            // the ordered terminal mailbox survives even a full data queue.
            Err(TrySendError::Full(_))=>Err("Forest connection incoming event queue full".into()),
            Err(TrySendError::Disconnected(_))=>{
                self.stop.store(true,Ordering::Release);
                Err("Forest incoming event receiver disconnected".into())
            }
        }
    }
    fn publish_terminal(&self,event:NetEvent)->Result<(),String>{
        if !matches!(&event,NetEvent::Closed(..)|NetEvent::Fault(_)){return Err("nonterminal socket event".into());}
        let mut slot=self.terminal.lock().map_err(error)?;
        if slot.is_some(){return Err("Forest terminal socket event was not retired".into());}
        *slot=Some(event);Ok(())
    }
    fn drain_retired_outgoing(&self,retired:u64)->Result<(),String>{
        let gate=self.outgoing_admission.lock().map_err(error)?;
        if gate.active.is_some()||gate.retired_through!=retired{return Err("Forest outgoing drain lacks exact retired generation".into());}
        // Bounded by the actual channel caps; releasing each Charged frame
        // returns its byte reservation. No accepted next writer can exist.
        for queue in [&self.rx,&self.pose_rx,&self.status_rx,&self.action_rx,&self.story_rx,
            &self.breath_rx,&self.tools_rx,&self.industry_view_rx,&self.dynamic_rx]{
            loop{match queue.try_recv(){
                Ok(outgoing) if outgoing.connection<=retired=>drop(outgoing),
                Ok(_)=>return Err("Forest future outgoing generation in retired queue".into()),
                Err(TryRecvError::Empty)=>break,
                Err(TryRecvError::Disconnected)=>return Err("Forest outgoing sender disconnected".into()),
            }}
        }
        Ok(())
    }
    fn finish_retirement(&self,connection:u64,reason:String)->bool{
        if self.stopped()||self.publish_terminal(NetEvent::Closed(connection,reason)).is_err()||!self.await_retirement(){return false;}
        match self.drain_retired_outgoing(connection){
            Ok(())=>true,
            Err(e)=>{if !self.stopped(){let _=self.publish_terminal(NetEvent::Fault(e));}false}
        }
    }
    fn await_retirement(&self)->bool{
        // This is the socket worker, never the main simulation. Exactly one
        // generation may be pending. Drop/explicit shutdown also wakes it.
        while !self.stopped(){
            match self.terminal.lock(){Ok(slot) if slot.is_none()=>return true,Ok(_)=>{},Err(_)=>return false}
            thread::sleep(IO_TICK);
        }
        false
    }
}
fn configure_stream(stream: &TcpStream, read: Duration, write: Duration) -> Result<(), String> {
    stream.set_nonblocking(false).map_err(error)?;
    stream.set_nodelay(true).map_err(error)?;
    stream.set_read_timeout(Some(read)).map_err(error)?;
    stream.set_write_timeout(Some(write)).map_err(error)
}
fn ws_config(max_recv: usize) -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(max_recv))
        .max_frame_size(Some(max_recv))
        .max_write_buffer_size(transport::MAX_FOREST_WIRE_BYTES + (1 << 20))
}
fn server_handshake(stream: TcpStream, ticket: JoinTicket) -> Result<WebSocket<TcpStream>, String> {
    ticket.scope.validate_socket(&stream, ticket.address, true)?;
    configure_stream(&stream, HANDSHAKE_TIMEOUT, HANDSHAKE_TIMEOUT)?;
    let mut ws =
        tungstenite::accept_with_config(stream, Some(ws_config(transport::MAX_GUEST_WIRE_BYTES)))
            .map_err(error)?;
    match ws.read().map_err(error)? {
        Message::Binary(bytes) if ticket.matches(&bytes) => {}
        _ => return Err("Forest preview capability/world rejected".into()),
    }
    configure_stream(ws.get_mut(), IO_TICK, WRITE_TIMEOUT)?;
    Ok(ws)
}
fn client_handshake(ticket: JoinTicket) -> Result<WebSocket<TcpStream>, String> {
    ticket.scope.validate_join(ticket.address)?;
    let server = SocketAddr::V4(ticket.address);
    let stream = TcpStream::connect_timeout(&server, HANDSHAKE_TIMEOUT).map_err(error)?;
    ticket.scope.validate_socket(&stream, ticket.address, false)?;
    configure_stream(&stream, HANDSHAKE_TIMEOUT, HANDSHAKE_TIMEOUT)?;
    let (mut ws, _) = tungstenite::client::client_with_config(
        format!("ws://{server}/"),
        stream,
        Some(ws_config(transport::MAX_FOREST_WIRE_BYTES)),
    )
    .map_err(error)?;
    ws.send(Message::Binary(ticket.auth().into()))
        .map_err(error)?;
    configure_stream(ws.get_mut(), IO_TICK, WRITE_TIMEOUT)?;
    Ok(ws)
}
fn connection_loop(
    worker: &Worker,
    connection: u64,
    mut ws: WebSocket<TcpStream>,
    receive_limit: usize,
) -> String {
    while !worker.stopped() && worker.disconnect.load(Ordering::Acquire) != connection {
        // Bounded write batch before each read. Stale queued frames are never
        // delivered onto the next authenticated connection.
        let mut reliable_drained = false;
        for _ in 0..8 {
            match worker.rx.try_recv() {
                Ok(mut outgoing) => {
                    if outgoing.connection == connection {
                        let bytes = std::mem::take(&mut outgoing.frame.bytes);
                        if let Err(e) = ws.send(Message::Binary(bytes.into())) {
                            return format!("Forest send: {e}");
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    reliable_drained = true;
                    break;
                }
                Err(TryRecvError::Disconnected) => return "Forest preview stopped".into(),
            }
        }
        // Both independently bounded optional slots are serviced only after
        // paid frost/control/ACK/recovery. Pose first, then at most one time
        // status: neither can starve the other at a low simulation frame rate.
        if reliable_drained {
            if let Ok(mut outgoing) = worker.pose_rx.try_recv() {
                if outgoing.connection == connection {
                    let bytes = std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e) = ws.send(Message::Binary(bytes.into())) {
                        return format!("Forest pose send: {e}");
                    }
                }
            }
            if let Ok(mut outgoing) = worker.status_rx.try_recv() {
                if outgoing.connection == connection {
                    let bytes = std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e) = ws.send(Message::Binary(bytes.into())) {
                        return format!("Forest optional status send: {e}");
                    }
                }
            }
            // The tiny action reply lane follows all already queued reliable
            // delta/control work and uses no paid slots. Socket failure is
            // still ordinary connection failure; queue congestion is not.
            if let Ok(mut outgoing)=worker.action_rx.try_recv(){
                if outgoing.connection==connection {
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional action send: {e}");}
                }
            }
            // Story has its own one-slot budget and follows reliable/pose/
            // time. The receiver may discard superseded snapshots safely.
            if let Ok(mut outgoing)=worker.story_rx.try_recv(){
                if outgoing.connection==connection {
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional story send: {e}");}
                }
            }
            // V11 retains its own independent slot.
            if let Ok(mut outgoing)=worker.breath_rx.try_recv(){
                if outgoing.connection==connection {
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional remote breath send: {e}");}
                }
            }
            if let Ok(mut outgoing)=worker.tools_rx.try_recv(){
                if outgoing.connection==connection{
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional remote tools send: {e}");}
                }
            }
            // V14 never holds a paid or existing observation slot.
            if let Ok(mut outgoing)=worker.industry_view_rx.try_recv(){
                if outgoing.connection==connection{
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional industry view send: {e}");}
                }
            }
            if let Ok(mut outgoing)=worker.dynamic_rx.try_recv(){
                if outgoing.connection==connection{
                    let bytes=std::mem::take(&mut outgoing.frame.bytes);
                    if let Err(e)=ws.send(Message::Binary(bytes.into())){return format!("Forest optional combined dynamic send: {e}");}
                }
            }
        }
        match ws.read() {
            Ok(Message::Binary(bytes)) => {
                // Only the host-role V8 reply is optional. Guest V8 requests
                // remain reliable, ordered with legacy controls/commands.
                if transport::is_action_reply(&bytes)||transport::is_equipment_reply(&bytes){
                    if bytes.len()<=receive_limit{let _=worker.try_action_reply_event(connection,&bytes);}
                    continue;
                }
                if transport::is_story_request(&bytes)||transport::is_any_story_host_frame(&bytes){
                    if bytes.len()<=receive_limit{let _=worker.try_story_event(connection,&bytes);}
                    continue;
                }
                if transport::is_remote_host_breath_frame(&bytes){
                    if bytes.len()<=receive_limit{let _=worker.try_remote_breath_event(connection,&bytes);}
                    continue;
                }
                if transport::is_remote_host_tools_frame(&bytes){
                    if bytes.len()<=receive_limit{let _=worker.try_remote_tools_event(connection,&bytes);}
                    continue;
                }
                if transport::is_industry_view_frame(&bytes){
                    if bytes.len()<=receive_limit{let _=worker.try_industry_view_event(connection,&bytes);}
                    continue;
                }
                if transport::is_hd_combined_dynamic_frame(&bytes){
                    if !transport::hd_combined_dynamic_frame_size_ok(&bytes){return "Forest combined dynamic frame exceeds exact role/shape bound".into();}
                    if transport::is_hd_combined_dynamic_observation(&bytes){
                        if bytes.len()<=receive_limit{let _=worker.try_hd_dynamic_event(connection,&bytes);}continue;
                    }
                }
                if transport::is_industry_topology_frame(&bytes)&&!transport::industry_topology_frame_size_ok(&bytes){
                    return "Forest mandatory industry topology frame exceeds exact role/shape bound".into();
                }
                if transport::is_hd_combined_topology_frame(&bytes)&&!transport::hd_combined_topology_frame_size_ok(&bytes){
                    return "Forest mandatory combined HD topology frame exceeds exact role/shape bound".into();
                }
                if transport::is_hd_combined_quiesce_frame(&bytes)&&!transport::hd_combined_quiesce_frame_size_ok(&bytes){
                    return "Forest V23 mutation frame exceeds exact role/shape bound".into();
                }
                if (paging::is_paged_frame(&bytes)||bytes.starts_with(b"FRPODL01"))&&bytes.len()>paging::PAGED_FRAME_MAX{return "Forest paged frame exceeds exact bounded page size".into();}
                if bytes.len() > receive_limit {
                    return "Forest receive message exceeds role limit".into();
                }
                let frame = match worker.inbound.reserve(bytes.to_vec()) {
                    Ok(f) => f,
                    Err(e) => return e,
                };
                if let Err(e) = worker.event(NetEvent::Packet(connection, frame)) {
                    return e;
                }
            }
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                if let Err(e) = ws.flush() {
                    return format!("Forest WS flush: {e}");
                }
            }
            Ok(Message::Close(_)) => return "Forest peer closed connection".into(),
            Ok(_) => return "Forest preview accepts binary packets only".into(),
            Err(WsError::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return format!("Forest disconnect: {e}"),
        }
    }
    "Forest connection stopped".into()
}
fn spawn_host_socket(
    address: SocketAddrV4,
    world: WorldIdentity,
    scope: TransportScope,
) -> Result<(Link, JoinTicket), String> {
    scope.validate_bind(address)?;
    SessionBinding::new(world, GUEST_PEER, 1).map_err(error)?;
    let listener = TcpListener::bind(address).map_err(error)?;
    listener.set_nonblocking(true).map_err(error)?;
    let std::net::SocketAddr::V4(actual) = listener.local_addr().map_err(error)? else {
        return Err("unexpected Forest bind address".into());
    };
    scope.validate_join(actual)?;
    if actual.ip()!=address.ip() || (address.port()!=0 && actual.port()!=address.port()) {
        return Err("Forest listener did not bind the exact specified interface".into());
    }
    let mut token = [0; 16];
    getrandom::fill(&mut token).map_err(error)?;
    let ticket = JoinTicket {
        address: actual,
        world,
        scope,
        token,
    };
    let (link, worker) = link_pair();
    thread::Builder::new()
        .name("forest-preview-host-scoped".into())
        .spawn(move || {
            // Tungstenite trace logs include full binary frames, including the
            // private auth capability. Bevy's log bridge follows this worker's
            // thread-local tracing dispatcher; keep game-wide logging intact.
            let _private_transport_logs = bevy::log::tracing::subscriber::set_default(
                bevy::log::tracing::subscriber::NoSubscriber::new(),
            );
            let mut generation = 0u64;
            while !worker.stopped() {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        if !scope.peer_allowed(peer) {
                            continue;
                        }
                        let ws = match server_handshake(stream, ticket) {
                            Ok(ws) => ws,
                            Err(_) => continue,
                        }; // never emit a claimed identity from unauthenticated bytes
                        let Some(next) = generation.checked_add(1) else {
                            let _ = worker.publish_terminal(NetEvent::Fault(
                                "Forest connection generation exhausted".into(),
                            ));
                            return;
                        };
                        generation = next;
                        if let Err(reason)=worker.event(NetEvent::Connected(generation)){
                            // Admission never entered the full queue; retire
                            // this generation without accepting its input.
                            drop(ws);
                            if !worker.finish_retirement(generation,reason){return;}
                            continue;
                        }
                        let reason = connection_loop(
                            &worker,
                            generation,
                            ws,
                            transport::MAX_GUEST_WIRE_BYTES,
                        );
                        if !worker.finish_retirement(generation,reason){return;}
                        // A saturated/closed connection is not a listener
                        // failure. Its old reliable frames/terminal have
                        // been consumed before any new authenticated join.

                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(IO_TICK),
                    Err(e) => {
                        let _ = worker.publish_terminal(NetEvent::Fault(format!("Forest accept: {e}")));
                        return;
                    }
                }
            }
        })
        .map_err(error)?;
    Ok((link, ticket))
}
fn spawn_guest_socket(ticket: JoinTicket) -> Result<Link, String> {
    ticket.scope.validate_join(ticket.address)?;
    SessionBinding::new(ticket.world, GUEST_PEER, 1).map_err(error)?;
    let (link, worker) = link_pair();
    thread::Builder::new()
        .name("forest-preview-guest-scoped".into())
        .spawn(move || {
            // Install before any handshake, retained through the final frame.
            // Explicit NetEvent diagnostics still reach the main thread.
            let _private_transport_logs = bevy::log::tracing::subscriber::set_default(
                bevy::log::tracing::subscriber::NoSubscriber::new(),
            );
            match client_handshake(ticket) {
                Ok(ws) => {
                    match worker.event(NetEvent::Connected(1)){
                        Ok(())=>{
                            let reason=connection_loop(&worker,1,ws,transport::MAX_FOREST_WIRE_BYTES);
                            let _=worker.publish_terminal(NetEvent::Closed(1,reason));
                        },Err(reason)=>{let _=worker.publish_terminal(NetEvent::Closed(1,reason));}
                    }
                }
                Err(e) => {
                    let _ = worker.publish_terminal(NetEvent::Fault(format!("Forest scoped join failed: {e}")));
                }
            }
        })
        .map_err(error)?;
    Ok(link)
}

/// State supplied exclusively by the *host's* actual movement/visible
/// first-contact logic. Local metres must share the same world frame. This
/// adapter grants only ground frost contacts, not roof/tree local overlays.
/// A guest wire direction is compared with this independently resolved contact.
#[derive(Clone, Copy, Debug)]
pub struct PeerAim {
    pub eye_m: DVec3,
    pub contact_m: DVec3,
    pub ground_direction: DVec3,
    pub visible_ground: bool,
    pub tool_index: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeatDenial {
    NoTrustedContact,
    StalePose,
    NotVisibleGround,
    InvalidPose,
    UnownedTool,
    OutOfReach,
    WrongAim,
    Cooldown,
    InvalidLedger,
}
#[derive(Default)]
struct Gate {
    aim: Option<(PeerAim, f64)>,
    ready_s: f64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeatRouteKind {
    Ground,
    Object,
    Configured,
}
/// Trusted per-operation geometry selection, not a decoded guest message.
/// The exact tool and clock remain owned by this host. Only canonical ground
/// may use the separately verified standing ground reach extension.
#[derive(Clone, Copy, Debug)]
pub struct RoutedPeerAim {
    pub aim: PeerAim,
    pub kind: HeatRouteKind,
    pub permitted_reach_m: f64,
}
/// Constructed only after a new zero-area FrostHost operation and the existing
/// accepted clock/ledger gate. Object owner gets no mutable Frost/Economy.
#[derive(Clone, Copy, Debug)]
pub struct AcceptedObjectPulse {
    binding: SessionBinding,
    sequence: u64,
    aim: PeerAim,
    pulse: HeatPulse,
}
impl AcceptedObjectPulse {
    pub fn binding(&self) -> SessionBinding {
        self.binding
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn aim(&self) -> PeerAim {
        self.aim
    }
    pub fn pulse(&self) -> HeatPulse {
        self.pulse
    }
}
/// Host-owned scene router. `resolve` is read-only and sees no guest hint:
/// the actual authenticated camera ray/geometry determines the route. It may
/// run for a duplicate; `commit_object` runs only for a newly accepted
/// object pulse. Caller revalidates exact current scene/contact and mutates
/// only its canonical visual marks. Errors after acceptance are not rollback.
#[derive(Debug)]
pub struct AcceptedConfiguredPulse {
    binding: SessionBinding,
    sequence: u64,
    source_sequence:u64,
    guest_equipment:Option<GuestEquipment>,
    aim: PeerAim,
    pulse: HeatPulse,
}
impl AcceptedConfiguredPulse {
    pub fn binding(&self)->SessionBinding { self.binding }
    pub fn sequence(&self)->u64 { self.sequence }
    pub(crate) fn source_sequence(&self)->u64{self.source_sequence}
    pub(crate) fn guest_equipment(&self)->Option<GuestEquipment>{self.guest_equipment}
    pub fn aim(&self)->PeerAim { self.aim }
    pub fn pulse(&self)->HeatPulse { self.pulse }
}
/// One genuine accepted local no-contact configured action. No aim, target,
/// delayed token or grant exists; only the consumed owner cadence/identity.
#[derive(Debug)]
pub struct AcceptedConfiguredActivation {
    binding:SessionBinding,sequence:u64,source_sequence:u64,guest_equipment:Option<GuestEquipment>,tool_index:usize,pulse:HeatPulse,
}
impl AcceptedConfiguredActivation {
    pub fn binding(&self)->SessionBinding{self.binding}
    pub fn sequence(&self)->u64{self.sequence}
    pub(crate) fn source_sequence(&self)->u64{self.source_sequence}
    pub(crate) fn guest_equipment(&self)->Option<GuestEquipment>{self.guest_equipment}
    pub fn tool_index(&self)->usize{self.tool_index}
    pub fn pulse(&self)->HeatPulse{self.pulse}
}
/// Trusted direct Hauch read from the same current real host scene resolver.
/// Any hit carries actual normal/point; a dry/air read carries no point.
#[derive(Clone,Copy,Debug)]
pub(crate) struct DirectActionRead {pub ray:ActionRay,pub contact:ActionContact}
/// Real positive-time current scene witness, not a client target or an
/// authorization to invent a delayed game effect.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ConfiguredGuestRead{Contact,NoContact}
pub trait RoutedHostHeat {
    fn resolve(
        &mut self,
        binding: SessionBinding,
        frost: &FrostSurface,
        economy: &ForestEconomy,
    ) -> Result<Option<RoutedPeerAim>, String>;
    fn commit_object(
        &mut self,
        accepted: AcceptedObjectPulse,
        frost: &FrostSurface,
    ) -> Result<bool, String>;
    /// Present only a successful trusted, current local scene read with no
    /// eligible snow contact. A missing/invalid route or remote intent is not
    /// this witness. The same local gate consumes it once before its callback.
    fn local_configured_no_contact(&self,_binding:SessionBinding)->Option<usize>{None}
    /// Real current local Hauch route, only from the actual native resolver.
    /// No legacy/cached aim, configured due, or unaccepted dry local action.
    fn local_direct_action(&self,_binding:SessionBinding,_index:usize)->Option<DirectActionRead>{None}
    fn guest_direct_action(&self,_binding:SessionBinding)->Option<DirectActionRead>{None}
    /// V9 independently resolved current equipped direct tool. The actual
    /// adapter must verify the exact binding/index and positive owner frame;
    /// historical routers cannot create a V9 permit by merely resolving aim.
    fn guest_equipment_action(&self,_binding:SessionBinding,_index:usize)->Option<DirectActionRead>{None}
    fn guest_configured_action(&self,_binding:SessionBinding,_equipped:GuestEquipment)->Option<ConfiguredGuestRead>{None}
    fn guest_action_object_revision(&self)->Option<u64>{None}
    fn commit_configured_activation(&mut self,_accepted:AcceptedConfiguredActivation,
        _economy:&ForestEconomy,_owner_now_s:f64)->Result<(),String>{
        Err("configured no-contact owner route not installed".into())
    }
    /// Distinct zero-area launch acknowledgement: no immediate direct hit.
    fn commit_configured(
        &mut self,
        _accepted: AcceptedConfiguredPulse,
        _frost: &FrostSurface,
        _economy: &ForestEconomy,
        _owner_now_s:f64,
    )->Result<(),String> {
        Err("configured heat owner route not installed".into())
    }
}
struct Grant {
    heat: HostHeatGrant,
    step_s: f64,
    denial: Option<HeatDenial>,
    object: Option<(PeerAim, HeatPulse)>,
    configured: Option<(PeerAim, HeatPulse)>,
    configured_activation:Option<(usize,HeatPulse)>,
    tool_index: Option<usize>,
}
fn denied(hint: DVec3, denial: HeatDenial) -> Grant {
    Grant {
        heat: HostHeatGrant {
            center: if unit(hint) { hint } else { DVec3::Y },
            radius_m: 0.,
            budget_m2: 0.,
        },
        step_s: 0.,
        denial: Some(denial),
        object: None,
        configured: None,
        configured_activation:None,
        tool_index:None,
    }
}
fn grant_for_aim(
    gate: &Gate,
    now: f64,
    world_radius: f64,
    economy: &ForestEconomy,
    hint: DVec3,
    aim: PeerAim,
    routed: Option<(HeatRouteKind, f64)>,
) -> Grant {
    let no = |reason| denied(hint, reason);
    let kind = routed.map_or(HeatRouteKind::Ground, |v| v.0);
    if kind == HeatRouteKind::Ground && !aim.visible_ground {
        return no(HeatDenial::NotVisibleGround);
    }
    if kind != HeatRouteKind::Ground && aim.visible_ground {
        return no(HeatDenial::InvalidPose);
    }
    if !aim.eye_m.is_finite()
        || !aim.contact_m.is_finite()
        || !unit(aim.ground_direction)
        || !unit(hint)
    {
        return no(HeatDenial::InvalidPose);
    }
    if routed.is_some()
        && aim
            .contact_m
            .try_normalize()
            .is_none_or(|d| d.distance(aim.ground_direction) * world_radius > MAX_HINT_ERROR_M)
    {
        return no(HeatDenial::InvalidPose);
    }
    let terms=if kind==HeatRouteKind::Configured {economy.server_configured_profile(aim.tool_index)}
        else {economy.server_pulse_profile(aim.tool_index)};
    let Some((pulse,step))=terms else {return no(HeatDenial::UnownedTool);};
    let base = f64::from(pulse.reach_m);
    let reach = routed.map_or(base, |v| v.1);
    // Trusted routed close gestures share the actual standing envelope.
    // The router has the real stance, first occluder and horizontal check;
    // independently reject more than the absolute configured maximum here.
    let max_reach = if matches!(kind,HeatRouteKind::Ground|HeatRouteKind::Object)
        && matches!(
            economy.tools()[aim.tool_index].id.as_str(),
            "atem" | "feuerstock"
        ) {
        (base + 1.25).hypot(1.25)
    } else {
        base
    };
    if !reach.is_finite() || reach <= 0. || reach > max_reach + 1e-7 {
        return no(HeatDenial::OutOfReach);
    }
    let distance = aim.eye_m.distance(aim.contact_m);
    if !distance.is_finite() || distance > reach + 1e-7 {
        return no(HeatDenial::OutOfReach);
    }
    if kind==HeatRouteKind::Object&&distance>base+1e-7{
        let Some(up)=aim.eye_m.try_normalize()else{return no(HeatDenial::OutOfReach)};
        let offset=aim.contact_m-aim.eye_m;let vertical=-up.dot(offset);
        if vertical<=0.||!vertical.is_finite()||(offset+up*vertical).length()>base+1e-7{
            return no(HeatDenial::OutOfReach)
        }
    }
    if hint.distance(aim.ground_direction) * world_radius > MAX_HINT_ERROR_M {
        return no(HeatDenial::WrongAim);
    }
    if now + TIME_EPS < gate.ready_s {
        return no(HeatDenial::Cooldown);
    }
    let (start, rate, _) = economy.persistence_terms();
    if !(economy.area() + pulse.budget_m2).is_finite()
        || !(start + (economy.area() + pulse.budget_m2) * rate).is_finite()
    {
        return no(HeatDenial::InvalidLedger);
    }
    if kind != HeatRouteKind::Ground {
        Grant {
            heat: HostHeatGrant {
                center: aim.ground_direction,
                radius_m: 0.,
                budget_m2: 0.,
            },
            step_s: step,
            denial: None,
            object: (kind==HeatRouteKind::Object).then_some((aim,pulse)),
            configured: (kind==HeatRouteKind::Configured).then_some((aim,pulse)),
            configured_activation:None,
            tool_index:Some(aim.tool_index),
        }
    } else {
        Grant {
            heat: HostHeatGrant {
                center: aim.ground_direction,
                radius_m: f64::from(pulse.radius_m),
                budget_m2: pulse.budget_m2,
            },
            step_s: step,
            denial: None,
            object: None,
            configured: None,
            configured_activation:None,
            tool_index:Some(aim.tool_index),
        }
    }
}
fn gate_grant(
    gate: &Gate,
    now: f64,
    world_radius: f64,
    economy: &ForestEconomy,
    hint: DVec3,
) -> Grant {
    let Some((aim, updated)) = gate.aim else {
        return denied(hint, HeatDenial::NoTrustedContact);
    };
    if now - updated > MAX_AIM_AGE_S {
        return denied(hint, HeatDenial::StalePose);
    }
    grant_for_aim(gate, now, world_radius, economy, hint, aim, None)
}
fn routed_grant(
    gate: &Gate,
    now: f64,
    world_radius: f64,
    economy: &ForestEconomy,
    hint: DVec3,
    route: Option<RoutedPeerAim>,
) -> Grant {
    let Some(route) = route else {
        return denied(hint, HeatDenial::NoTrustedContact);
    };
    grant_for_aim(
        gate,
        now,
        world_radius,
        economy,
        hint,
        route.aim,
        Some((route.kind, route.permitted_reach_m)),
    )
}
/// Local-only accepted empty action. Its zero-sized canonical command carries
/// no terrain contact; only the existing checked cooldown advances.
fn configured_activation_grant(gate:&Gate,now:f64,economy:&ForestEconomy,index:usize)->Grant{
    if index!=economy.selected_index(){return denied(DVec3::Y,HeatDenial::UnownedTool);}
    let Some((pulse,step))=economy.server_configured_profile(index) else{return denied(DVec3::Y,HeatDenial::UnownedTool);};
    if now+TIME_EPS<gate.ready_s{return denied(DVec3::Y,HeatDenial::Cooldown);}
    Grant{heat:HostHeatGrant{center:DVec3::Y,radius_m:0.,budget_m2:0.},step_s:step,denial:None,
        object:None,configured:None,configured_activation:Some((index,pulse)),tool_index:Some(index)}
}
/// Only the explicitly negotiated guest's verified current configured scene
/// may consume a dry action; never select the Host's tool or grant area.
fn configured_guest_activation(gate:&Gate,now:f64,economy:&ForestEconomy,index:usize)->Grant{
    if !(DIRECT_COUNT..EQUIPMENT_COUNT).contains(&index)||!economy.configured_heat_enabled(){return denied(DVec3::Y,HeatDenial::UnownedTool);}
    let Some((pulse,step))=economy.server_configured_profile(index) else{return denied(DVec3::Y,HeatDenial::UnownedTool);};
    if now+TIME_EPS<gate.ready_s{return denied(DVec3::Y,HeatDenial::Cooldown);}
    Grant{heat:HostHeatGrant{center:DVec3::Y,radius_m:0.,budget_m2:0.},step_s:step,denial:None,
        object:None,configured:None,configured_activation:Some((index,pulse)),tool_index:Some(index)}
}
// Freeze actual config identity for the running host, excluding legitimate
// changes to ownership, selected tool, area and spending. Root must separately
// match the saved WorldIdentity when restoring a joint frost/economy save.
fn direct_guest_activation(gate:&Gate,now:f64,economy:&ForestEconomy)->Grant{
    if economy.tools().first().is_none_or(|t|t.id!="atem"){
        return denied(DVec3::Y,HeatDenial::UnownedTool);
    }
    let Some((_,step))=economy.server_pulse_profile(0) else{return denied(DVec3::Y,HeatDenial::UnownedTool);};
    if now+TIME_EPS<gate.ready_s{return denied(DVec3::Y,HeatDenial::Cooldown);}
    Grant{heat:HostHeatGrant{center:DVec3::Y,radius_m:0.,budget_m2:0.},step_s:step,denial:None,
        object:None,configured:None,configured_activation:None,tool_index:Some(0)}
}
fn direct_equipment_activation(gate:&Gate,now:f64,economy:&ForestEconomy,index:usize)->Grant{
    if index>=DIRECT_COUNT{return denied(DVec3::Y,HeatDenial::UnownedTool);}
    let Some((_,step))=economy.server_pulse_profile(index) else{return denied(DVec3::Y,HeatDenial::UnownedTool);};
    if now+TIME_EPS<gate.ready_s{return denied(DVec3::Y,HeatDenial::Cooldown);}
    Grant{heat:HostHeatGrant{center:DVec3::Y,radius_m:0.,budget_m2:0.},step_s:step,denial:None,
        object:None,configured:None,configured_activation:None,tool_index:Some(index)}
}
fn wire_denial(d:HeatDenial)->ActionDenial{match d{
    HeatDenial::NoTrustedContact=>ActionDenial::NoTrustedContact,
    HeatDenial::StalePose=>ActionDenial::StalePose,
    HeatDenial::NotVisibleGround=>ActionDenial::NotVisibleGround,
    HeatDenial::InvalidPose=>ActionDenial::InvalidPose,
    HeatDenial::UnownedTool=>ActionDenial::UnownedTool,
    HeatDenial::OutOfReach=>ActionDenial::OutOfReach,
    HeatDenial::WrongAim=>ActionDenial::WrongAim,
    HeatDenial::Cooldown=>ActionDenial::Cooldown,
    HeatDenial::InvalidLedger=>ActionDenial::InvalidLedger,
}}
fn economy_profile(economy: &ForestEconomy) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |bytes: &[u8]| {
        for &b in bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let (start, rate, _) = economy.persistence_terms();
    add(&[u8::from(economy.sandbox())]);
    add(&start.to_bits().to_le_bytes());
    add(&rate.to_bits().to_le_bytes());
    for t in economy.tools() {
        add(t.id.as_bytes());
        add(&[0]);
        add(&t.price.to_bits().to_le_bytes());
        add(&t.area_per_s.to_bits().to_le_bytes());
        add(&t.reach_m.to_bits().to_le_bytes());
        add(&t.pulse_s.to_bits().to_le_bytes());
        add(&t.width_m.map(f32::to_bits).unwrap_or(0).to_le_bytes());
        add(&[u8::from(t.supported)]);
        // Keep legacy direct-only profile identical. Include exact terms
        // only when the explicit new configured capability is installed.
        if t.supported {
            if let ForestHeatEffect::Configured(effect)=&t.effect {
                add(b"ConfiguredHeatV1\0");
                add(effect.profile_id.as_bytes());
                add(&[0]);
                add(&effect.area_per_activation_m2.to_bits().to_le_bytes());
                add(&effect.visual_travel_m_per_s.to_bits().to_le_bytes());
                if let Some((_,interval))=t.configured_heat_terms(){add(&interval.to_bits().to_le_bytes());}
            }
        }
    }
    h
}

#[derive(Debug)]
pub struct HostAction {
    /// None means local request denied before issuing a sequence. Guest
    /// denials are accepted zero-area deltas to advance its command frontier.
    pub delta: Option<Arc<ReplicaDelta>>,
    pub credited_m2: f64,
    /// Local owner metadata only; not a new wire field/receipt or a second
    /// payout. Deferred configured results retain the original actor/tool.
    pub paid_after_m2:f64,
    pub credited_euros:f64,
    pub initiating_peer:u64,
    pub tool_index:Option<usize>,
    /// A genuine accepted zero-area object pulse, distinct from a denied heat.
    pub accepted_object: bool,
    pub accepted_configured: bool,
    pub object_changed: bool,
    pub denial: Option<HeatDenial>,
    /// A transport failure never rolls back an already authoritative receipt.
    pub send_failure: Option<String>,
    remote_accepted_breath: Option<RemoteAcceptedBreath>,
    remote_accepted_direct: Option<RemoteAcceptedDirect>,
}
/// Local, read-only presentation evidence from a negotiated guest Hauch.
/// This is the actual admitted Host action and final contact, not a new
/// wire field, thaw capability, held state, or payment receipt.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RemoteAcceptedBreath {
    pub binding: SessionBinding,
    pub command_sequence: u64,
    pub source_sequence: u64,
    /// V8 uses the fixed Hauch; V9/V10 also bind its exact equipped generation.
    pub equipment: Option<GuestEquipment>,
    pub ray: ActionRay,
    pub contact: ActionContact,
}
/// Local Host observation of the exact admitted V9/V10 Guest direct
/// action. Reuse its existing typed result; this is never another wire
/// frame, gameplay command, inferred hit, pose or payment. The V8/V11
/// Hauch path remains separate, and index zero must use only that existing
/// renderer when both observations are present.
#[derive(Clone,Copy,Debug)]
pub(crate) struct RemoteAcceptedDirect{
    pub binding:SessionBinding,
    pub decision:EquipmentActionDecision,
}
impl HostAction {
    pub(crate) fn remote_accepted_direct(&self)->Option<RemoteAcceptedDirect>{self.remote_accepted_direct}
    fn remember_remote_accepted_direct(&mut self,binding:SessionBinding,mode:EquipmentWireMode,decision:EquipmentActionDecision){
        let EquipmentActionOutcome::Accepted{contact,..}=decision.outcome else{return;};
        let index=usize::from(decision.equipped.index);
        if self.remote_accepted_direct.is_some()||self.denial.is_some()||self.send_failure.is_some()||self.accepted_configured
            ||self.initiating_peer!=GUEST_PEER||binding.peer!=GUEST_PEER||index>=DIRECT_COUNT||self.tool_index!=Some(index)
            ||decision.validate_for(mode).is_err(){return;}
        let Some(delta)=self.delta.as_deref()else{return;};
        if delta.world!=binding.world||delta.accepted.peer!=binding.peer||delta.accepted.session!=binding.session
            ||delta.accepted.sequence!=decision.command_sequence||delta.sequence!=decision.source_sequence{return;}
        let no_ground=self.credited_m2==0.&&self.credited_euros==0.&&delta.frost.newly_thawed_m2==0.
            &&delta.frost.changed_tiles.is_empty();
        let matches_receipt=match contact{
            ActionContact::Ground{changed,..}=>!self.accepted_object&&changed==(self.credited_m2>0.)
                &&changed==(delta.frost.newly_thawed_m2>0.),
            ActionContact::Object{changed,..}=>self.accepted_object&&changed==self.object_changed&&no_ground,
            ActionContact::NoContact(_)=>!self.accepted_object&&no_ground,
        };
        if matches_receipt{self.remote_accepted_direct=Some(RemoteAcceptedDirect{binding,decision});}
    }
    /// This observed event is not durable state. The renderer must still
    /// match the current authenticated peer, pose, source and scene before use.
    pub(crate) fn remote_accepted_breath(&self) -> Option<RemoteAcceptedBreath> {
        self.remote_accepted_breath
    }

    fn remember_remote_accepted_breath(&mut self, binding:SessionBinding,
        equipment:Option<GuestEquipment>, ray:ActionRay, contact:ActionContact) {
        if self.denial.is_some() || self.send_failure.is_some() || self.accepted_configured
            || self.initiating_peer!=GUEST_PEER || self.tool_index!=Some(0) || binding.peer!=GUEST_PEER
            || equipment.is_some_and(|e|e.index!=0 || e.generation==0) {return;}
        let Some(delta)=self.delta.as_deref() else{return;};
        if delta.world!=binding.world || delta.accepted.peer!=binding.peer
            || delta.accepted.session!=binding.session {return;}
        let matches_receipt=match contact {
            ActionContact::Ground{changed,..}=>!self.accepted_object && changed==(self.credited_m2>0.),
            ActionContact::Object{changed,..}=>self.accepted_object && changed==self.object_changed
                && self.credited_m2==0. && self.credited_euros==0.,
            ActionContact::NoContact(_)=>!self.accepted_object && self.credited_m2==0. && self.credited_euros==0.
                && delta.frost.newly_thawed_m2==0. && delta.frost.changed_tiles.is_empty(),
        };
        let command_sequence=delta.accepted.sequence;
        let source_sequence=delta.sequence;
        // Hauch keeps its narrower existing V8 structural ray/contact limit,
        // even when negotiated within the larger V9/V10 catalogue.
        if !matches_receipt || (GuestActionDecision{command_sequence,source_sequence,
            outcome:ActionOutcome::Accepted{ray,contact}}).validate().is_err(){return;}
        self.remote_accepted_breath=Some(RemoteAcceptedBreath{binding,command_sequence,
            source_sequence,equipment,ray,contact});
    }
}
#[derive(Debug)]
pub enum HostEvent {
    Connected(SessionBinding),
    Disconnected(String),
    Heat(HostAction),
    Movement {
        binding: SessionBinding,
        intent: GuestMovementIntent,
    },
    Duplicate {
        accepted_through: u64,
    },
    Error(String),
}
#[derive(Debug)]
pub enum GuestEvent {
    Ready(SessionBinding),
    Delta {
        sequence: u64,
        area_m2: f64,
        /// Exact keys of the already validated/applied canonical packet, not
        /// a guest-generated receipt. Empty means no frost invalidation even
        /// when an accepted dry/action/denial command advanced the frontier.
        changed_tiles: Vec<FrostTileKey>,
    },
    Recovered {
        sequence: u64,
    },
    Duplicate {
        sequence: u64,
    },
    Acknowledged {
        accepted_through: u64,
    },
    MovementAcknowledged {
        accepted_through: u64,
    },
    PoseConfirmed {
        sequence: u64,
        host_tick: u64,
    },
    /// Framing/session/frontier verified, canonical world-mark validation is
    /// required by the existing GuestObjectReplica before presentation.
    ObjectPacket {
        binding: SessionBinding,
        packet: ObjectHostPacket,
    },
    /// Only an actual authenticated V8 reply matched against this binding's
    /// own *applied* canonical delta. Never produced from cumulative ACKs.
    ActionDecision { binding:SessionBinding, decision:GuestActionDecision },
    EquipmentShop {binding:SessionBinding,result:EquipmentOrderResult},
    EquipmentAction {binding:SessionBinding,decision:EquipmentActionDecision},
    /// A one-shot V10 actual accepted queue event matched to this binding's
    /// own applied launch and (for ground) the canonical applied due receipt.
    ConfiguredLifecycle{binding:SessionBinding,event:ConfiguredLifecycle},
    /// Separate authenticated real HOST_PEER accepted direct Hauch notice,
    /// matched to the actual applied canonical source/command on this guest.
    RemoteHostBreath{binding:SessionBinding,event:RemoteHostBreath},
    /// Real current Host selection and separately verified original action reads.
    RemoteHostTools{binding:SessionBinding,frame:RemoteHostToolsFrame},
    Disconnected(String),
    Error(String),
}

/// Durable counterpart to the ordinary `.forest-preview` save. It freezes the
/// authenticated replica frontier *and* the exact saved wallet/config identity.
/// Keep this private beside the same authoritative save, not in player UI.
/// Neither a newer/older wallet with equal paid area nor a differently shaped
/// mask with equal area may silently resume this network session.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PreviewCoopResume {
    snapshot: ReplicaSnapshot,
    save_world: ForestWorldIdentity,
    wallet: ForestWallet,
    economy_profile: u64,
}

/// Binding-local equipment and exactly-once UI-order identity. Ownership,
/// spending and heat still belong to the single existing actual economy.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ConfiguredDueProof{source:u64,session:u64,command:u64,changed:bool}
struct ConfiguredLaunchProof{command:u64,source:u64,equipped:GuestEquipment,path:bool,
    started:Option<ConfiguredLifecycle>,due:Option<ConfiguredDueProof>}
struct HostEquipmentState{
    binding:SessionBinding,mode:EquipmentWireMode,equipped:GuestEquipment,serial:u64,refresh:bool,
    pending:Option<EquipmentOrder>,last_order:Option<EquipmentOrderResult>,
    pending_object_actions:VecDeque<EquipmentActionDecision>,
    configured_launches:VecDeque<ConfiguredLaunchProof>,clock_sent_at:Option<Instant>,
}
impl HostEquipmentState{
    fn new(binding:SessionBinding,mode:EquipmentWireMode)->Self{Self{binding,mode,equipped:GuestEquipment::initial(),serial:0,refresh:true,
        pending:None,last_order:None,pending_object_actions:VecDeque::new(),configured_launches:VecDeque::new(),clock_sent_at:None}}
    fn note_configured(&mut self,command:u64,source:u64,equipped:GuestEquipment,path:bool){
        if !self.mode.configured()||self.equipped!=equipped{return;}
        if self.configured_launches.len()>=CONFIGURED_REPLY_PROOFS{self.configured_launches.pop_front();}
        self.configured_launches.push_back(ConfiguredLaunchProof{command,source,equipped,path,started:None,due:None});
    }
    fn queue(&mut self,order:EquipmentOrder)->Result<(),String>{
        if self.serial==0{return Err("V9 catalogue not ready".into());}
        let complete=self.last_order.map_or(0,|r|r.order.sequence);
        if order.sequence<complete{return Ok(());}
        if order.sequence==complete{
            if self.last_order.is_none_or(|r|r.order!=order){return Err("conflicting V9 retry".into());}
            self.refresh=true;return Ok(());
        }
        if self.pending.is_some_and(|o|o==order){return Ok(());}
        if self.pending.is_some()||complete.checked_add(1)!=Some(order.sequence){return Err("V9 shop order gap/conflict".into());}
        self.pending=Some(order);Ok(())
    }
    fn snapshot(&self,economy:&ForestEconomy,source:u64)->Result<EquipmentSnapshot,String>{
        if economy.sandbox()||self.mode.configured()&&!economy.configured_heat_enabled()||economy.tools().len()!=EQUIPMENT_COUNT||economy.tools().iter().zip(EQUIPMENT_IDS).any(|(t,id)|t.id!=id){
            return Err("foreign V9 actual catalogue".into());
        }
        let mut owned_mask=0u16;let mut direct_mask=0u16;let mut offers=[None;EQUIPMENT_COUNT];
        for (i,t) in economy.tools().iter().enumerate(){
            if economy.is_owned(i){owned_mask|=1<<i;}
            if !self.mode.allows(i){continue;}
            if let Some((pulse,step,configured))=economy.catalog_heat_terms(i).filter(|(_,_,c)|*c==(i>=DIRECT_COUNT)){
                offers[i]=Some(EquipmentOffer{price:t.price,budget_m2:pulse.budget_m2,reach_m:pulse.reach_m,radius_m:pulse.radius_m,step_s:step});
                if !configured{direct_mask|=1<<i;}
            }
        }
        let snapshot=EquipmentSnapshot{serial:self.serial.checked_add(1).ok_or("V9 status sequence exhausted")?,source_sequence:source,
            equipped:self.equipped,owned_mask,direct_mask,balance:economy.balance(),offers,last_order:self.last_order};
        snapshot.validate_for(self.mode).map_err(str::to_owned)?;Ok(snapshot)
    }
    fn complete(&mut self,economy:&mut ForestEconomy,allowed:bool){
        let Some(order)=self.pending.take()else{return;};
        let result=(||->Result<EquipmentOrderOutcome,EquipmentDenial>{
            if !allowed{return Err(EquipmentDenial::Access);}
            if order.expected_generation!=self.equipped.generation{return Err(EquipmentDenial::StaleEquipment);}
            let index=usize::from(order.index);
            let tool=economy.tools().get(index).ok_or(EquipmentDenial::Unavailable)?;
            if !self.mode.allows(index)||tool.id!=EQUIPMENT_IDS[index]||!tool.supported
                ||economy.catalog_heat_terms(index).is_none_or(|(_,_,c)|c!=(index>=DIRECT_COUNT))
                ||(index>=DIRECT_COUNT&&!economy.configured_heat_enabled()){return Err(EquipmentDenial::Unavailable);}
            let equip=order.kind!=EquipmentOrderKind::Purchase;
            let buy=order.kind!=EquipmentOrderKind::Equip;
            // Preflight every possible failure before the one actual debit.
            let generation=if equip&&self.equipped.index!=order.index{self.equipped.generation.checked_add(1).ok_or(EquipmentDenial::Exhausted)?}
                else{self.equipped.generation};
            if !buy&&!economy.is_owned(index){return Err(EquipmentDenial::NotOwned);}
            let purchased=if buy{economy.purchase(index).map_err(|_|EquipmentDenial::EconomyRejected)?}else{false};
            if equip{let next=GuestEquipment{index:order.index,generation};
                if next!=self.equipped{self.configured_launches.clear();}
                self.equipped=next;self.pending_object_actions.clear();}
            // The one shared tool purchase never selects the Host's equipment.
            Ok(EquipmentOrderOutcome::Granted{purchased,equipped:self.equipped})
        })().unwrap_or_else(EquipmentOrderOutcome::Denied);
        self.last_order=Some(EquipmentOrderResult{order,outcome:result});self.refresh=true;
    }
}
#[derive(Default)]
struct HostRemoteTools{
    supported:bool,binding:Option<SessionBinding>,selection:Option<(Option<u8>,u64)>,
    direct:Option<RemoteHostToolEvent>,last_send:Option<Instant>,
}
impl HostRemoteTools{
    fn reset_binding(&mut self){self.binding=None;self.direct=None;self.last_send=None;}
    fn equipment(&self)->Option<RemoteHostToolEquipment>{let(index,generation)=self.selection?;Some(RemoteHostToolEquipment{index:index?,generation})}
    fn refresh_selection(&mut self,economy:&ForestEconomy)->Option<()>{
        let i=economy.selected_index();
        let index=(i>0&&EQUIPMENT_IDS.get(i).is_some_and(|id|economy.tools().get(i).is_some_and(|t|t.id==*id))
            &&if i<DIRECT_COUNT{economy.server_pulse_profile(i).is_some()}else{economy.server_configured_profile(i).is_some()}).then_some(i as u8);
        if let Some((old,generation))=self.selection{
            if old!=index{self.selection=Some((index,generation.checked_add(1)?));self.last_send=None;}
        }else{self.selection=Some((index,1));}
        Some(())
    }
}
fn local_remote_tool_event(local:SessionBinding,action:&HostAction,read:DirectActionRead,revision:Option<u64>,
    equipment:RemoteHostToolEquipment,command:u64,source:u64)->Option<RemoteHostToolEvent>{
    if local.peer!=HOST_PEER||action.initiating_peer!=HOST_PEER||action.tool_index!=Some(usize::from(equipment.index))
        ||action.denial.is_some()||action.send_failure.is_some()||action.accepted_configured{return None;}
    let delta=action.delta.as_deref()?;
    if delta.world!=local.world||delta.accepted.peer!=HOST_PEER||delta.accepted.session!=local.session
        ||delta.accepted.sequence!=command||delta.sequence!=source{return None;}
    let contact=match read.contact{
        ActionContact::Ground{point_body,normal_body,..} if !action.accepted_object=>{
            let changed=action.credited_m2>0.;if changed!=(delta.frost.newly_thawed_m2>0.){return None;}
            ActionContact::Ground{point_body,normal_body,changed}
        }
        ActionContact::Object{point_body,normal_body,..} if action.accepted_object=>{
            if action.credited_m2!=0.||action.credited_euros!=0.||delta.frost.newly_thawed_m2!=0.||!delta.frost.changed_tiles.is_empty(){return None;}
            ActionContact::Object{point_body,normal_body,revision:revision?,changed:action.object_changed}
        }
        _=>return None,
    };
    Some(RemoteHostToolEvent::Direct{equipment,command_sequence:command,source_sequence:source,ray:read.ray,contact})
}
#[derive(Default)]
struct HostIndustryTopology{
    selected:bool,last_serial:u64,
    offer:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
    ack:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
    grant:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
}
impl HostIndustryTopology{
    fn clear(&mut self){self.offer=None;self.ack=None;self.grant=None;}
    fn ready(&self,binding:SessionBinding)->bool{
        !self.selected||self.grant.is_some_and(|(b,c)|b==binding&&self.offer==Some((b,c))&&self.ack==Some((b,c)))
    }
    fn accept_ack(&mut self,binding:SessionBinding,c:transport::IndustryTopologyChallenge){
        if self.selected&&self.offer==Some((binding,c)){self.ack=Some((binding,c));}
    }
}
/// Independent V17 current socket challenge on the existing reliable
/// queue. Only the exact native owner proof may produce its Grant.
#[derive(Default)]
struct HostHdCombinedTopology{
    selected:bool,last_serial:u64,mutation_enabled:bool,last_mutation:u64,
    quiesce:Option<(SessionBinding,transport::HdCombinedQuiesce,bool)>,
    offer:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    ack:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    grant:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    dynamic_sent:VecDeque<transport::HdCombinedDynamicFrame>,dynamic_ack:Option<transport::HdCombinedDynamicFrontier>,
    dynamic_retired:Option<transport::HdCombinedDynamicFrame>,
}
impl HostHdCombinedTopology{
    fn clear(&mut self){
        if let Some(last)=self.dynamic_sent.pop_back(){self.dynamic_retired=Some(last);}
        self.dynamic_sent.clear();self.dynamic_ack=None;self.offer=None;self.ack=None;self.grant=None;self.quiesce=None;
    }
    fn ready(&self,binding:SessionBinding)->bool{
        self.selected&&self.quiesce.is_none()&&self.grant.is_some_and(|(b,c)|b==binding&&self.offer==Some((b,c))&&self.ack==Some((b,c))
            &&self.dynamic_ack.is_some_and(|f|f.challenge==c))
    }
    fn dynamic_known(&self,frontier:transport::HdCombinedDynamicFrontier)->bool{
        self.dynamic_ack==Some(frontier)||self.dynamic_sent.iter().any(|r|r.frontier()==frontier)
    }
    fn accept_dynamic_ack(&mut self,b:SessionBinding,frontier:transport::HdCombinedDynamicFrontier){
        if self.selected&&self.offer==Some((b,frontier.challenge))&&self.dynamic_known(frontier)&&self.dynamic_ack.is_none(){self.dynamic_ack=Some(frontier);}
    }
    fn accept_ack(&mut self,b:SessionBinding,c:transport::HdCombinedTopologyChallenge){
        if self.selected&&self.offer==Some((b,c)){self.ack=Some((b,c));}
    }
    fn accept_quiesce_ack(&mut self,b:SessionBinding,q:transport::HdCombinedQuiesce){
        if self.mutation_enabled&&self.quiesce==Some((b,q,false)){self.quiesce=Some((b,q,true));}
    }
    fn retired_mutation_controls(&self,b:SessionBinding)->bool{
        self.mutation_enabled&&self.last_mutation>0&&!self.ready(b)
    }
}
#[derive(Resource)]
pub struct PreviewCoopHost {
    link: Link,
    ticket: JoinTicket,
    replica: FrostHost,
    active: Option<(u64, SessionBinding)>,
    // Exact one pending retirement after a close outside ordered poll. The
    // old physical peer must be cleared before any later Connected even if
    // the worker's eventual Closed carries the now-inactive socket ID.
    pending_retirement:Option<(SessionBinding,String)>,
    local_session: u64,
    local_sequence: u64,
    last_guest_session: u64,
    guest_movement_sequence: u64,
    local_partner_heat:bool,local_partner_action_sequence:u64,
    pose_enabled: bool,
    // Selected immutable extended profile and current authenticated v6 lane.
    // v3 and v6 share the same existing bounded presentation queue slot.
    fleet_limits:Option<FleetWireLimits>,
    fleet_lane:Option<HostFleetLane>,
    object_enabled: bool,
    object_sent: Option<(u64, u64)>,
    world_time_enabled: bool,
    world_time_sent: Option<WorldTimeSnapshot>,
    story_supported:bool,
    action_supported:bool,
    action_requested:bool,
    equipment_supported:bool,equipment_mode:EquipmentWireMode,equipment:Option<HostEquipmentState>,
    pending_object_actions:VecDeque<GuestActionDecision>,
    remote_breath_supported:bool,
    remote_breath_binding:Option<SessionBinding>,
    remote_breath_pending:Option<(SessionBinding,RemoteHostBreath,Instant)>,
    remote_tools:HostRemoteTools,
    story_requested:bool,
    industry_view_supported:bool,industry_view_requested:bool,
    industry_view_claim:Option<SessionBinding>,industry_view_attempt:Option<Instant>,
    industry_topology:HostIndustryTopology,
    hd_combined_topology:HostHdCombinedTopology,
    paged_enabled:bool,paged_start:Option<u64>,paged_serial:u64,paged_transfer:Option<PagedHostTransfer>,paged_last_sent:u64,paged_aux:VecDeque<Vec<u8>>,
    story_attempt:Option<Instant>,
    pose_sequence: u64,
    last_pose_tick: u64,
    last_pose_at: Option<f64>,
    clock_s: f64,
    local_gate: Gate,
    guest_gate: Gate,
    dead_reported: bool,
    profile: u64,
    // None is every historical mode (compact tool-only remains direct only).
    // Some is the explicitly selected, typed adapter's compact Extended
    // configured capability, frozen for the lifetime of this actual owner.
    compact_extended_configured:Option<bool>,
}
impl PreviewCoopHost {
    pub fn bind(
        address: SocketAddrV4,
        world: WorldIdentity,
        surface: FrostSurface,
        economy: &ForestEconomy,
    ) -> Result<Self, String> {
        Self::bind_scoped(address, world, surface, economy, TransportScope::LocalOnly)
    }
    pub fn bind_scoped(
        address: SocketAddrV4, world: WorldIdentity, surface: FrostSurface,
        economy: &ForestEconomy, scope: TransportScope,
    ) -> Result<Self, String> {
        scope.validate_bind(address)?;
        let mut replica = FrostHost::new(world, surface).map_err(replica_error)?;
        replica
            .authorize_session(HOST_PEER, 1)
            .map_err(replica_error)?;
        Self::start(address, world, replica, 1, 0, economy, false, scope,None)
    }
    /// Explicit separately selected compact Normal tool-only fresh owner.
    pub(crate) fn bind_compact_scoped(
        address:SocketAddrV4,world:WorldIdentity,surface:FrostSurface,
        economy:&ForestEconomy,scope:TransportScope,
    )->Result<Self,String>{
        Self::bind_selected_compact_scoped(address,world,surface,economy,scope,None)
    }
    /// Called only by the explicit opaque typed Extended world adapter. The
    /// old compact tool-only path above never passes this capability.
    pub(crate) fn bind_compact_extended_scoped(
        address:SocketAddrV4,world:WorldIdentity,surface:FrostSurface,economy:&ForestEconomy,
        scope:TransportScope,configured:bool,
    )->Result<Self,String>{Self::bind_selected_compact_scoped(address,world,surface,economy,scope,Some(configured))}
    fn bind_selected_compact_scoped(
        address:SocketAddrV4,world:WorldIdentity,surface:FrostSurface,economy:&ForestEconomy,
        scope:TransportScope,selected:Option<bool>,
    )->Result<Self,String>{
        scope.validate_bind(address)?;
        let mut replica=FrostHost::new_compact(world,surface).map_err(replica_error)?;
        replica.authorize_session(HOST_PEER,1).map_err(replica_error)?;
        Self::start(address,world,replica,1,0,economy,false,scope,selected)
    }
    /// Consume the exact already validated compact Host, never an expanded
    /// legacy snapshot or replayed receipt. New session frontier as before.
    pub(crate) fn restore_compact_host_scoped(
        address:SocketAddrV4,replica:FrostHost,economy:&ForestEconomy,scope:TransportScope,
    )->Result<Self,String>{Self::restore_selected_compact_host(address,replica,economy,scope,None)}
    /// Explicit already validated compact Extended detached Host. Exact
    /// opaque world/profile selection is checked in the typed adapter before
    /// this transport receives its sole real compensated replica and wallet.
    pub(crate) fn restore_compact_extended_host_scoped(
        address:SocketAddrV4,replica:FrostHost,economy:&ForestEconomy,scope:TransportScope,configured:bool,
    )->Result<Self,String>{Self::restore_selected_compact_host(address,replica,economy,scope,Some(configured))}
    fn restore_selected_compact_host(address:SocketAddrV4,mut replica:FrostHost,economy:&ForestEconomy,
        scope:TransportScope,selected:Option<bool>,
    )->Result<Self,String>{
        scope.validate_bind(address)?;
        let meta=replica.compact_metadata().map_err(replica_error)?;
        meta.validate(replica.surface(),meta.world).map_err(replica_error)?;
        let local_session=meta.peers.iter().find(|p|p.peer==HOST_PEER)
            .map_or(Ok(1),|p|p.session.checked_add(1).ok_or("Forest host session exhausted"))?;
        let last_guest_session=meta.peers.iter().find(|p|p.peer==GUEST_PEER).map_or(0,|p|p.session);
        replica.authorize_session(HOST_PEER,local_session).map_err(replica_error)?;
        Self::start(address,meta.world,replica,local_session,last_guest_session,economy,true,scope,selected)
    }
    /// Restore the persisted replica frontier from the *same* authority save
    /// as the already-restored economy. Never combine with an older wallet.
    /// New sessions on both peers, old epoch must NOT be reused for a new world.
    pub fn restore(
        address: SocketAddrV4,
        snapshot: ReplicaSnapshot,
        economy: &ForestEconomy,
    ) -> Result<Self, String> {
        Self::restore_scoped(address, snapshot, economy, TransportScope::LocalOnly)
    }
    pub fn restore_scoped(
        address: SocketAddrV4, snapshot: ReplicaSnapshot, economy: &ForestEconomy, scope: TransportScope,
    ) -> Result<Self, String> {
        scope.validate_bind(address)?;
        let world = snapshot.world;
        let local_session =
            snapshot
                .peers
                .iter()
                .find(|p| p.peer == HOST_PEER)
                .map_or(Ok(1), |p| {
                    p.session
                        .checked_add(1)
                        .ok_or("Forest host session exhausted")
                })?;
        let last_guest_session = snapshot
            .peers
            .iter()
            .find(|p| p.peer == GUEST_PEER)
            .map_or(0, |p| p.session);
        let mut replica = FrostHost::restore(snapshot).map_err(replica_error)?;
        replica
            .authorize_session(HOST_PEER, local_session)
            .map_err(replica_error)?;
        Self::start(
            address,
            world,
            replica,
            local_session,
            last_guest_session,
            economy,
            true,
            scope,
            None,
        )
    }
    /// Capture both durable records from one immutable host tick. The caller
    /// must persist them together or fail closed on a dangling/mismatched pair.
    /// A valid solo save alone intentionally cannot restore a session frontier.
    pub fn capture_resume(
        &self,
        save_world: &ForestWorldIdentity,
        economy: &ForestEconomy,
    ) -> Result<(ForestSave, PreviewCoopResume), String> {
        self.assert_ledger(economy)?;
        if self.compact_authority().is_some(){return Err("compact Host requires typed compact checkpoint capture".into());}
        let saved = preview_persistence::capture_preview(save_world, self.surface(), economy)?;
        let snapshot = self.snapshot();
        if saved.frost != snapshot.frost
            || saved.wallet.paid_area_m2.to_bits() != snapshot.authoritative_area_m2.to_bits()
        {
            return Err("Forest coop save does not match the exact authority frontier".into());
        }
        let resume = PreviewCoopResume {
            snapshot,
            save_world: saved.world.clone(),
            wallet: saved.wallet.clone(),
            economy_profile: self.profile,
        };
        Ok((saved, resume))
    }

    /// Accept a freshly validated loaded preview only if the complete frost,
    /// wallet, config and network world match this captured resume witness.
    /// Validation runs before any listener starts; on success both the owned
    /// restored economy and host are returned without replaying receipts.
    pub fn restore_resume(
        address: SocketAddrV4,
        expected_network_world: WorldIdentity,
        expected_save_world: &ForestWorldIdentity,
        resume: PreviewCoopResume,
        loaded: LoadedPreview,
    ) -> Result<(Self, ForestEconomy), String> {
        if resume.snapshot.world != expected_network_world
            || &resume.save_world != expected_save_world
        {
            return Err("Forest coop resume world identity mismatch".into());
        }
        let saved = preview_persistence::capture_preview(
            expected_save_world,
            &loaded.frost,
            &loaded.economy,
        )?;
        if resume.wallet != saved.wallet
            || resume.economy_profile != economy_profile(&loaded.economy)
            || resume.snapshot.frost != saved.frost
            || resume.snapshot.authoritative_area_m2.to_bits() != loaded.paid_area_m2.to_bits()
            || resume.wallet.paid_area_m2.to_bits() != loaded.paid_area_m2.to_bits()
        {
            return Err(
                "Forest coop resume frost/wallet/config does not match saved checkpoint".into(),
            );
        }
        let host = Self::restore(address, resume.snapshot, &loaded.economy)?;
        Ok((host, loaded.economy))
    }

    fn start(
        address: SocketAddrV4,
        world: WorldIdentity,
        replica: FrostHost,
        local_session: u64,
        last_guest_session: u64,
        economy: &ForestEconomy,
        restored: bool,
        scope: TransportScope,
        compact_extended_configured:Option<bool>,
    ) -> Result<Self, String> {
        Self::start_selected(address,world,replica,local_session,last_guest_session,economy,restored,scope,compact_extended_configured,false)
    }
    fn start_selected(address:SocketAddrV4,world:WorldIdentity,replica:FrostHost,local_session:u64,last_guest_session:u64,
        economy:&ForestEconomy,restored:bool,scope:TransportScope,compact_extended_configured:Option<bool>,local:bool)->Result<Self,String>{
        if !Self::paid_frontier_matches(&replica,economy,compact_extended_configured) {
            return Err("Forest host wallet is not the matching paid authority ledger".into());
        }
        let(link,ticket)=if local{
            if scope!=TransportScope::LocalOnly||compact_extended_configured!=Some(true){return Err("local split requires explicit compact configured authority".into());}
            // Internal identity only: no listener, external invitation or second replica.
            (Link::local_only(),JoinTicket{address:SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),world,scope,token:[0;16]})
        }else{spawn_host_socket(address,world,scope)?};
        // Restore/restart cannot reset a pending cooldown early. Use maximum
        // actual owned configured tool period, no hardcoded heat interval.
        let ready = if restored {
            economy
                .tools()
                .iter()
                .enumerate()
                .filter_map(|(i, _)| economy.server_pulse_profile(i).or_else(||{
                    (compact_extended_configured==Some(true)).then(||economy.server_configured_profile(i)).flatten()
                }).map(|(_,step)|step))
                .fold(0.0_f64, f64::max)
        } else {
            0.0
        };
        Ok(Self {
            link,
            ticket,
            replica,
            active: None,
            pending_retirement:None,
            local_session,
            local_sequence: 0,
            last_guest_session,
            guest_movement_sequence: 0,
            local_partner_heat:false,local_partner_action_sequence:0,
            pose_enabled: false,
            fleet_limits:None,
            fleet_lane:None,
            object_enabled: false,
            object_sent: None,
            world_time_enabled: false,
            world_time_sent: None,
            story_supported:false,story_requested:false,story_attempt:None,
            industry_view_supported:false,industry_view_requested:false,industry_view_claim:None,industry_view_attempt:None,
            industry_topology:HostIndustryTopology::default(),
            hd_combined_topology:HostHdCombinedTopology::default(),
            paged_enabled:false,paged_start:None,paged_serial:0,paged_transfer:None,paged_last_sent:0,paged_aux:VecDeque::new(),
            action_supported:false,action_requested:false,pending_object_actions:VecDeque::new(),
            remote_breath_supported:false,remote_breath_binding:None,remote_breath_pending:None,
            remote_tools:HostRemoteTools::default(),
            compact_extended_configured,
            equipment_supported:false,equipment_mode:EquipmentWireMode::DirectV9,equipment:None,
            pose_sequence: 0,
            last_pose_tick: 0,
            last_pose_at: None,
            clock_s: 0.0,
            local_gate: Gate {
                aim: None,
                ready_s: ready,
            },
            guest_gate: Gate {
                aim: None,
                ready_s: ready,
            },
            dead_reported: false,
            profile: economy_profile(economy),
        })
    }
    pub(crate) fn bind_local_split(world:WorldIdentity,surface:FrostSurface,economy:&ForestEconomy)->Result<Self,String>{
        let mut replica=FrostHost::new_compact(world,surface).map_err(replica_error)?;
        replica.authorize_session(HOST_PEER,1).map_err(replica_error)?;
        Self::start_selected(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),world,replica,1,0,economy,false,TransportScope::LocalOnly,Some(true),true)
    }
    pub(crate) fn restore_local_split(mut replica:FrostHost,economy:&ForestEconomy)->Result<Self,String>{
        let meta=replica.compact_metadata().map_err(replica_error)?;meta.validate(replica.surface(),meta.world).map_err(replica_error)?;
        let local_session=meta.peers.iter().find(|p|p.peer==HOST_PEER).map_or(Ok(1),|p|p.session.checked_add(1).ok_or("Forest host session exhausted"))?;
        let guest=meta.peers.iter().find(|p|p.peer==GUEST_PEER).map_or(0,|p|p.session);
        replica.authorize_session(HOST_PEER,local_session).map_err(replica_error)?;
        Self::start_selected(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),meta.world,replica,local_session,guest,economy,true,TransportScope::LocalOnly,Some(true),true)
    }
    pub(crate) fn local_split_selected(&self)->bool{self.link.local_selected()}
    pub(crate) fn queue_local_partner_join(&mut self)->Result<(),String>{
        if !self.local_split_selected()||self.active.is_some()||!self.link.local_idle()||!self.equipment_supported
            ||!self.hd_combined_topology.selected{return Err("local partner cannot join current authority".into());}
        let id=self.last_guest_session.checked_add(1).ok_or("local partner session exhausted")?;
        self.link.local_queue(NetEvent::Connected(id))
    }
    pub(crate) fn queue_local_partner_leave(&mut self)->Result<(),String>{
        if !self.local_split_selected(){return Err("not a local partner endpoint".into());}self.local_partner_heat=false;
        if let Some((id,_))=self.active{self.link.local_queue(NetEvent::Closed(id,"Local partner left".into()))?;}Ok(())
    }
    pub(crate) fn queue_local_partner_input(&mut self,mut movement:transport::GuestMovementIntent,heat:bool,shop:Option<(EquipmentOrderKind,usize)>)->Result<(),String>{
        if !self.local_split_selected(){return Err("not a local partner input endpoint".into());}self.local_partner_heat=false;
        let Some((id,binding))=self.active else{return Ok(());};
        if !self.industry_topology_control_ready(binding)||!self.fleet_peer_ready(){return Ok(());}
        if !self.link.local_idle(){return Ok(()); /* queued leave/join takes priority */}
        movement.sequence=self.guest_movement_sequence.checked_add(1).ok_or("local movement sequence exhausted")?;
        let request=GuestRequest::Movement(movement);
        let movement=transport::encode_guest(binding,&request).map_err(error)?;
        let Some(lane)=self.equipment.as_ref().filter(|l|l.binding==binding&&l.serial>0)else{return Ok(());};
        let order=if let Some((kind,index))=shop{
            let index=u8::try_from(index).map_err(error)?;
            if usize::from(index)>=EQUIPMENT_COUNT||lane.pending.is_some(){return Err("invalid current local equipment selection".into());}
            let sequence=lane.last_order.map_or(0,|r|r.order.sequence).checked_add(1).ok_or("local order exhausted")?;
            Some(transport::encode_equipment_request_for(binding,lane.mode,GuestEquipmentRequest::Shop(EquipmentOrder{sequence,expected_generation:lane.equipped.generation,index,kind})).map_err(error)?)
        }else{None};
        self.link.local_packet(id,movement)?;
        if let Some(order)=order{self.link.local_packet(id,order)?;}else{self.local_partner_heat=heat;}Ok(())
    }
    pub(crate) fn local_partner_equipment_snapshot(&self,economy:&ForestEconomy)->Option<EquipmentSnapshot>{
        if !self.local_split_selected(){return None;}
        let lane=self.equipment.as_ref().filter(|l|self.active_binding()==Some(l.binding)&&l.serial>0)?;
        let mut snapshot=lane.snapshot(economy,self.sequence()).ok()?;snapshot.serial=lane.serial;Some(snapshot)
    }
    /// Called only after same-world native station/industry AND dynamic proof.
    pub(crate) fn confirm_local_split_topology(&mut self,binding:SessionBinding,c:transport::HdCombinedTopologyChallenge,
        dynamic:transport::HdCombinedDynamicFrontier)->Result<(),String>{
        if !self.local_split_selected()||self.offered_hd_combined_topology()!=Some((binding,c))||self.hd_combined_topology.grant.is_some()
            ||self.hd_combined_dynamic_current_sent().is_none_or(|f|f.frontier()!=dynamic||f.binding()!=binding){
            return Err("foreign current local topology proof".into());}
        self.hd_combined_topology.accept_dynamic_ack(binding,dynamic);self.hd_combined_topology.accept_ack(binding,c);
        if self.pending_hd_combined_topology_ack()!=Some((binding,c))||!self.hd_combined_dynamic_acknowledged(binding,c){return Err("local native proof not accepted".into());}Ok(())
    }
    pub fn join_ticket(&self) -> JoinTicket {
        self.ticket
    }
    pub fn surface(&self) -> &FrostSurface {
        self.replica.surface()
    }
    pub fn sequence(&self) -> u64 {
        self.replica.sequence()
    }
    pub fn area_m2(&self) -> f64 {
        self.replica.area_m2()
    }
    pub fn snapshot(&self) -> ReplicaSnapshot {
        self.replica.snapshot()
    }
    pub fn active_binding(&self) -> Option<SessionBinding> {
        self.active.map(|(_, b)| b)
    }
    pub(crate) fn install_guest_action_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.action_supported||self.equipment_supported||self.clock_s!=0.{
            return Err("foreign or already active V8 activation support".into());
        }
        self.action_supported=true;Ok(())
    }
    pub(crate) fn guest_action_supported(&self)->bool{self.action_supported}
    /// Orthogonal, opt-in observation capability. Does not select a guest
    /// action/equipment mode or change the actual immutable world profile.
    pub(crate) fn install_remote_host_breath(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.remote_breath_supported||self.clock_s!=0.{
            return Err("foreign or already active V11 Host observation".into());
        }
        self.remote_breath_supported=true;Ok(())
    }
    pub(crate) fn remote_host_breath_observing(&self)->bool{
        self.remote_breath_supported&&self.active_binding().is_some_and(|b|self.remote_breath_binding==Some(b))
    }
    pub(crate) fn install_remote_host_tools(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.remote_tools.supported||self.clock_s!=0.{
            return Err("foreign or already active V13 Host observation".into());
        }self.remote_tools.supported=true;Ok(())
    }
    pub(crate) fn remote_host_tools_observing(&self)->bool{
        self.remote_tools.supported&&self.active_binding().is_some_and(|b|self.remote_tools.binding==Some(b))
    }
    /// Actual owner selection, refreshed both before dispatch and after shop.
    /// Do not use any receiving Guest selection or a tool inferred from an event.
    pub(crate) fn prepare_remote_host_tools(&mut self,economy:&ForestEconomy)->Option<RemoteHostToolEquipment>{
        self.remote_tools.direct=None;
        if !self.remote_tools.supported{return None;}
        self.remote_tools.refresh_selection(economy)?;
        self.remote_host_tools_observing().then(||self.remote_tools.equipment()).flatten()
    }
    pub(crate) fn publish_remote_host_tools(&mut self,economy:&ForestEconomy,confirmed_frame:u64,events:&[RemoteHostToolEvent]){
        if !self.remote_host_tools_observing(){self.remote_tools.direct=None;return;}
        let pending=self.remote_tools.direct.take();
        if self.remote_tools.refresh_selection(economy).is_none(){return;}
        let Some((id,binding))=self.active else{return;};
        let Some((index,generation))=self.remote_tools.selection else{return;};
        let configured_owner_bits=index.filter(|i|usize::from(*i)>=DIRECT_COUNT).map(|_|self.configured_owner_now_s().to_bits());
        let stamp=RemoteHostToolStamp{host_session:self.local_session,generation,index,source_sequence:self.sequence(),confirmed_frame,configured_owner_bits};
        let mut frame=RemoteHostToolsFrame{stamp,events:[None;REMOTE_TOOLS_EVENT_SLOTS]};
        let mut len=0;
        for event in pending.into_iter().chain(events.iter().copied()){
            if len>=REMOTE_TOOLS_EVENT_SLOTS{break;}
            if event.validate(stamp).is_err(){continue;}
            let revision=match event{
                RemoteHostToolEvent::Direct{contact:ActionContact::Object{revision,..},..}=>Some(revision),
                RemoteHostToolEvent::Configured{phase:ConfiguredLifecyclePhase::Object{object_revision,..},..}=>Some(object_revision),_=>None,
            };
            if revision.is_some_and(|r|!self.object_enabled||self.object_sent.map(|(_,sent)|sent)!=Some(r)){continue;}
            frame.events[len]=Some(event);
            if frame.validate().is_ok(){len+=1;}else{frame.events[len]=None;}
        }
        // Missing optional media is dropped, not replayed. A current idle
        // stamp renews the short optical lease independently of paid traffic.
        if len==0&&self.remote_tools.last_send.is_some_and(|t|t.elapsed()<Duration::from_millis(100)){return;}
        if let Ok(bytes)=transport::encode_remote_host_tools_reply(binding,RemoteHostToolsReply::Frame(frame)){
            if self.link.try_send_remote_tools(id,bytes){self.remote_tools.last_send=Some(Instant::now());}
        }
    }
    pub(crate) fn install_guest_equipment(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.equipment_supported||self.action_supported||self.clock_s!=0.{
            return Err("foreign or already active V9 equipment capability".into());}
        self.equipment_supported=true;Ok(())
    }
    /// Only the actual frozen configured extended adapter may select this
    /// before the first network owner poll. V9 and V8 remain disjoint.
    pub(crate) fn install_guest_configured_equipment(&mut self,world:WorldIdentity)->Result<(),String>{
        self.install_guest_equipment(world)?;self.equipment_mode=EquipmentWireMode::ConfiguredV10;Ok(())
    }
    pub(crate) fn guest_configured_equipment_supported(&self)->bool{self.equipment_supported&&self.equipment_mode.configured()}
    pub(crate) fn guest_equipment_supported(&self)->bool{self.equipment_supported}
    pub(crate) fn guest_equipment(&self,binding:SessionBinding)->Option<GuestEquipment>{
        let lane=self.equipment.as_ref().filter(|e|e.binding==binding&&e.serial>0)?;
        (self.active_binding()==Some(binding)).then_some(lane.equipped)
    }
    /// Called only at the actual Host frame tail, after all heat/story/mark
    /// and local shop checks. `allowed` must be the genuine current trusted
    /// Host guest-scene binding, not any guest-supplied shop flag/position.
    /// Pending commands are consumed even on denial. Snapshot delivery loss
    /// cannot replay a debited order: its exact immutable result remains.
    pub(crate) fn commit_guest_equipment_frame(&mut self,economy:&mut ForestEconomy,allowed:Option<SessionBinding>)->Result<(),String>{
        let Some((id,binding))=self.active else{return Ok(());};
        if !self.equipment_supported||self.equipment.as_ref().is_none_or(|e|e.binding!=binding){return Ok(());}
        self.assert_ledger(economy)?;
        let source=self.replica.sequence();
        let selected=economy.selected_index();
        let topology_ready=self.industry_topology_control_ready(binding);
        let lane=self.equipment.as_mut().expect("actual active equipment lane");
        // Preflight catalogue/serial before any potential purchase.
        if lane.pending.is_some()||lane.refresh{let _=lane.snapshot(economy,source)?;}
        lane.complete(economy,allowed==Some(binding)&&topology_ready);
        if economy.selected_index()!=selected{return Err("V9 purchase altered Host mount".into());}
        if lane.refresh{
            let snapshot=lane.snapshot(economy,source)?;
            if let Ok(bytes)=transport::encode_equipment_reply_for(binding,lane.mode,HostEquipmentReply::Snapshot(snapshot)){
                if self.link.try_send_action_reply(id,bytes){lane.serial=snapshot.serial;lane.refresh=false;}
            }
        }
        self.assert_ledger(economy)
    }
    pub(crate) fn install_industry_topology_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.industry_topology.selected||self.hd_combined_topology.selected
            ||self.compact_authority().is_none()||self.compact_extended_configured.is_none(){
            return Err("V15 requires inactive actual compact Extended Host".into());
        }
        self.industry_topology.selected=true;Ok(())
    }
    pub(crate) fn install_hd_combined_topology_support(&mut self,world:WorldIdentity,mutation_enabled:bool)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.industry_topology.selected||self.hd_combined_topology.selected
            ||self.compact_authority().is_none()||self.compact_extended_configured.is_none(){
            return Err("V17 requires inactive actual compact combined HD Host".into());
        }
        self.hd_combined_topology.selected=true;self.hd_combined_topology.mutation_enabled=mutation_enabled;Ok(())
    }
    pub(crate) fn industry_topology_locked(&self)->bool{(self.industry_topology.selected||self.hd_combined_topology.selected)&&self.active.is_some()}
    pub(crate) fn industry_topology_control_ready(&self,binding:SessionBinding)->bool{
        self.active_binding()==Some(binding)&&(!self.paged_enabled||self.paged_live())&&if self.hd_combined_topology.selected{self.hd_combined_topology.ready(binding)}
            else{self.industry_topology.ready(binding)}
    }
    fn reset_industry_topology(&mut self){
        if self.industry_topology.selected||self.hd_combined_topology.selected{
            self.industry_topology.clear();self.hd_combined_topology.clear();self.guest_gate.aim=None;
        }
    }
    pub(crate) fn industry_topology_offer_needed(&self)->Option<SessionBinding>{
        if !self.industry_topology.selected||self.industry_topology.offer.is_some()||!self.world_time_enabled{return None;}
        self.active_binding()
    }
    /// Real owner/native proof producer supplies the existing exact bounded
    /// FRINDVW1 read and its typed immutable structural stamp. Same actual
    /// Frost source and prior queued real V5 frame required. Reliable queue.
    pub(crate) fn publish_industry_topology_offer(&mut self,binding:SessionBinding,stamp:u64,body:Vec<u8>)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if current!=binding||self.industry_topology_offer_needed()!=Some(binding){
            return Err("foreign or already offered industry topology challenge".into());
        }
        let(source,frame,revision)=transport::industry_topology_body_frontier(binding,&body).map_err(error)?;
        if self.sequence()!=source{return Err("industry topology offer needs actual current Host Frost".into());}
        if self.world_time_sent.is_none_or(|t|t.confirmed_frame!=frame){return Ok(false);}
        let serial=self.industry_topology.last_serial.checked_add(1).ok_or("industry topology challenge exhausted")?;
        let c=transport::IndustryTopologyChallenge{serial,source,frame,revision,stamp};
        let bytes=transport::encode_industry_topology_offer(binding,c,body).map_err(error)?;
        self.link.send(id,bytes)?;
        self.industry_topology.last_serial=serial;self.industry_topology.offer=Some((binding,c));Ok(true)
    }
    pub(crate) fn pending_industry_topology_ack(&self)->Option<(SessionBinding,transport::IndustryTopologyChallenge)>{
        let row=self.industry_topology.ack?;
        (self.industry_topology.selected&&self.active_binding()==Some(row.0)
            &&self.industry_topology.offer==Some(row)&&self.industry_topology.grant.is_none()).then_some(row)
    }
    /// Native caller must independently verify exact current immutable
    /// owner rows and actual propagated original Host geometry before grant.
    /// No grant merely from receipt of a Guest ACK or optional V14 panel.
    pub(crate) fn grant_industry_topology(&mut self,binding:SessionBinding,c:transport::IndustryTopologyChallenge,
        current_revision:u64,current_stamp:u64)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if current!=binding||self.pending_industry_topology_ack()!=Some((binding,c))
            ||current_revision!=c.revision||current_stamp!=c.stamp||self.sequence()<c.source
            ||self.world_time_sent.is_none_or(|t|t.confirmed_frame<c.frame){
            return Err("industry topology grant lacks exact current acknowledged challenge".into());
        }
        self.link.send(id,transport::encode_industry_topology_host_message(binding,transport::IndustryTopologyHostMessage::Grant(c)).map_err(error)?)?;
        self.industry_topology.grant=Some((binding,c));Ok(true)
    }
    pub(crate) fn revoke_industry_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if !self.industry_topology.selected||current!=binding{return Err("foreign industry topology revoke".into());}
        let old=self.industry_topology.offer;
        self.reset_industry_topology();
        if let Some((b,c))=old.filter(|(b,_)|*b==binding){
            self.link.send(id,transport::encode_industry_topology_host_message(b,transport::IndustryTopologyHostMessage::Revoke(c)).map_err(error)?)?;
            return Ok(true);
        }Ok(false)
    }
    pub(crate) fn hd_combined_topology_offer_needed(&self)->Option<SessionBinding>{
        if !self.hd_combined_topology.selected||self.paged_enabled&&!self.paged_live()||self.hd_combined_topology.quiesce.is_some()||self.hd_combined_topology.offer.is_some()||!self.world_time_enabled{return None;}
        self.active_binding()
    }
    pub(crate) fn publish_hd_combined_topology_offer(&mut self,binding:SessionBinding,source:u64,frame:u64,revision:u64,stamp:u64,
        station:transport::CombinedStationRead,industry:Vec<u8>)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if current!=binding||self.hd_combined_topology_offer_needed()!=Some(binding)||self.sequence()!=source{
            return Err("foreign current combined topology offer frontier".into());
        }
        if self.world_time_sent.is_none_or(|t|t.confirmed_frame!=frame){return Ok(false);}
        let serial=self.hd_combined_topology.last_serial.checked_add(1).ok_or("combined topology challenge exhausted")?;
        let c=transport::HdCombinedTopologyChallenge{serial,source,frame,industry_revision:revision,static_stamp:stamp};
        self.link.send(id,transport::encode_hd_combined_topology_offer(binding,c,station,industry).map_err(error)?)?;
        self.hd_combined_topology.last_serial=serial;self.hd_combined_topology.offer=Some((binding,c));Ok(true)
    }
    pub(crate) fn offered_hd_combined_topology(&self)->Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>{
        let row=self.hd_combined_topology.offer?;
        (self.hd_combined_topology.selected&&self.active_binding()==Some(row.0)).then_some(row)
    }
    pub(crate) fn pending_hd_combined_topology_ack(&self)->Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>{
        let row=self.hd_combined_topology.ack?;
        (self.offered_hd_combined_topology()==Some(row)&&self.hd_combined_topology.grant.is_none()).then_some(row)
    }
    pub(crate) fn grant_hd_combined_topology(&mut self,binding:SessionBinding,c:transport::HdCombinedTopologyChallenge,
        revision:u64,stamp:u64)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if current!=binding||self.pending_hd_combined_topology_ack()!=Some((binding,c))
            ||self.hd_combined_topology.dynamic_ack.is_none_or(|f|f.challenge!=c)
            ||revision!=c.industry_revision||stamp!=c.static_stamp||self.sequence()<c.source
            ||self.world_time_sent.is_none_or(|t|t.confirmed_frame<c.frame){return Err("combined HD Grant lacks exact current acknowledged challenge".into());}
        self.link.send(id,transport::encode_hd_combined_topology_host_message(binding,transport::HdCombinedTopologyHostMessage::Grant(c)).map_err(error)?)?;
        self.hd_combined_topology.grant=Some((binding,c));Ok(true)
    }
    pub(crate) fn hd_combined_dynamic_current_sent(&self)->Option<&transport::HdCombinedDynamicFrame>{
        let p=self.hd_combined_topology.dynamic_sent.back()?;
        (self.offered_hd_combined_topology()==Some((p.binding(),p.frontier().challenge))
            &&self.sequence()==p.frontier().source&&self.world_time_sent==Some(p.clock())).then_some(p)
    }
    pub(crate) fn hd_combined_dynamic_acknowledged(&self,binding:SessionBinding,c:transport::HdCombinedTopologyChallenge)->bool{
        self.offered_hd_combined_topology()==Some((binding,c))&&self.hd_combined_topology.dynamic_ack.is_some_and(|f|f.challenge==c)
    }
    /// A bounded actual successfully queued frontier history admits a delayed
    /// exact initial ACK without freezing the owner clock. No perpetual ACK
    /// stream, and no changing duplicate or retained old binding can grant.
    pub(crate) fn publish_hd_combined_dynamic(&mut self,frame:transport::HdCombinedDynamicFrame)->Result<bool,String>{
        let Some((id,binding))=self.active else{return Ok(false);};let f=frame.frontier();
        if frame.binding()!=binding||self.offered_hd_combined_topology()!=Some((binding,f.challenge))
            ||self.sequence()!=f.source||self.world_time_sent!=Some(frame.clock()){
            return Ok(false);
        }
        let mut distinct=true;
        if let Some(old)=self.hd_combined_topology.dynamic_sent.back(){distinct=old.accept_same_lease_successor(&frame).map_err(error)?;}
        else if let Some(old)=self.hd_combined_topology.dynamic_retired.as_ref(){
            if f.frame<=old.frontier().frame{return Ok(false);}
            old.accept_rebound_successor(&frame).map_err(error)?;
        }
        if !distinct&&self.hd_combined_topology.dynamic_ack.is_some(){return Ok(false);}
        let bytes=transport::encode_hd_combined_dynamic_host_message(binding,&transport::HdCombinedDynamicHostMessage::Frame(frame.clone())).map_err(error)?;
        if !self.link.try_send_hd_dynamic(id,bytes){return Ok(false);}
        if distinct{
            const RECENT:usize=32;
            if self.hd_combined_topology.dynamic_sent.len()>=RECENT{self.hd_combined_topology.dynamic_sent.pop_front();}
            self.hd_combined_topology.dynamic_sent.push_back(frame);
        }Ok(true)
    }
    pub(crate) fn revoke_hd_combined_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if !self.hd_combined_topology.selected||current!=binding{return Err("foreign combined topology revoke".into());}
        if self.hd_combined_topology.quiesce.is_some(){return Ok(false);}
        let old=self.offered_hd_combined_topology();self.reset_industry_topology();
        if let Some((b,c))=old{self.link.send(id,transport::encode_hd_combined_topology_host_message(b,
            transport::HdCombinedTopologyHostMessage::Revoke(c)).map_err(error)?)?;return Ok(true);}Ok(false)
    }
    /// Only actual selected V19+ matching socket with a current old native
    /// grant. Reliable request is enqueued before retiring that grant; no
    /// paid command is admitted until exact ACK and native current recheck.
    pub(crate) fn begin_hd_combined_quiesce(&mut self,b:SessionBinding)->Result<transport::HdCombinedQuiesce,String>{
        let(id,current)=self.active.ok_or("actual mutation peer unavailable")?;
        if !self.hd_combined_topology.mutation_enabled||self.local_split_selected()||current!=b||!self.hd_combined_topology.ready(b)
            ||self.hd_combined_topology.quiesce.is_some(){return Err("current granted V19 mutation peer required".into());}
        let(_,challenge)=self.hd_combined_topology.grant.ok_or("old topology grant unavailable")?;
        let serial=self.hd_combined_topology.last_mutation.checked_add(1).ok_or("mutation serial exhausted")?;
        let q=transport::HdCombinedQuiesce{challenge,serial};
        self.link.send(id,transport::encode_hd_combined_quiesce_request(b,q).map_err(error)?)?;
        self.reset_industry_topology();self.hd_combined_topology.last_mutation=serial;
        self.hd_combined_topology.quiesce=Some((b,q,false));self.local_partner_heat=false;
        Ok(q)
    }
    pub(crate) fn hd_combined_quiesce(&self)->Option<(SessionBinding,transport::HdCombinedQuiesce,bool)>{
        let row=self.hd_combined_topology.quiesce?;(self.active_binding()==Some(row.0)).then_some(row)
    }
    pub(crate) fn finish_hd_combined_quiesce(&mut self,b:SessionBinding,q:transport::HdCombinedQuiesce,require_ack:bool)->Result<(),String>{
        let Some((binding,current,acked))=self.hd_combined_quiesce()else{return Err("mutation binding retired before completion".into());};
        if (binding,current)!=(b,q)||require_ack&&!acked{return Err("foreign or unacknowledged mutation completion".into());}
        self.hd_combined_topology.quiesce=None;Ok(())
    }
    pub(crate) fn install_industry_view_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.industry_view_supported
            ||self.compact_authority().is_none()||self.compact_extended_configured.is_none(){
            return Err("industry view requires inactive selected compact Extended Host".into());
        }
        self.industry_view_supported=true;Ok(())
    }
    fn reset_industry_view_binding(&mut self){
        self.industry_view_requested=false;self.industry_view_claim=None;self.industry_view_attempt=None;
    }
    pub(crate) fn take_industry_view_request(&mut self)->Option<SessionBinding>{
        if !self.industry_view_supported||!self.world_time_enabled||!self.industry_view_requested
            ||self.industry_view_attempt.is_some_and(|t|t.elapsed()<INDUSTRY_VIEW_INTERVAL){return None;}
        let(_,binding)=self.active?;
        self.industry_view_requested=false;self.industry_view_claim=Some(binding);
        self.industry_view_attempt=Some(Instant::now());Some(binding)
    }
    /// Only a current frame-tail consumer may answer the one taken demand.
    /// Caller supplies actual encoded IndustryView from its closed owner and
    /// first queues that exact actual confirmed V5 clock (force_latest).
    pub(crate) fn send_industry_view(&mut self,binding:SessionBinding,body:Vec<u8>)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if !self.industry_view_supported||current!=binding||self.industry_view_claim!=Some(binding){
            return Err("foreign or unclaimed industry view demand".into());
        }
        self.industry_view_claim=None;
        let bytes=transport::encode_industry_view_payload(binding,body).map_err(error)?;
        let(source,frame)=transport::industry_view_payload_frontier(binding,&bytes).map_err(error)?;
        if self.sequence()!=source{return Err("industry view is not current Host Frost".into());}
        if self.world_time_sent.is_none_or(|clock|clock.confirmed_frame!=frame){
            self.industry_view_requested=true;return Ok(false);
        }
        let queued=self.link.try_send_industry_view(id,bytes);
        if !queued{self.industry_view_requested=true;}Ok(queued)
    }
    pub(crate) fn install_story_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.active.is_some()||self.story_supported{return Err("foreign or already active story support".into());}
        self.story_supported=true;Ok(())
    }
    /// A valid explicit request coalesces to one attempt. No encode/snapshot
    /// work when not requested, even when every heat frame changes the world.
    pub(crate) fn take_story_request(&mut self)->Option<SessionBinding>{
        if !self.story_supported||!self.story_requested||self.story_attempt.is_some_and(|t|t.elapsed()<STORY_INTERVAL){return None;}
        let binding=self.active_binding()?;
        self.story_requested=false;self.story_attempt=Some(Instant::now());Some(binding)
    }
    pub(crate) fn send_story_snapshot(&mut self,binding:SessionBinding,bytes:Vec<u8>)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        let selected=if self.compact_authority().is_some(){transport::compact_story_host_frontier(current,&bytes)}
            else{transport::story_host_frontier(current,&bytes)};
        if !self.story_supported||current!=binding||selected.map_err(error)?!=self.sequence(){
            return Err("foreign optional story frontier".into());
        }
        let queued=self.link.try_send_story(id,bytes);
        if !queued{self.story_requested=true;}
        Ok(queued)
    }
    /// Internal setup only, from GlobalCoopWorld's actual frozen terms,
    /// before the native owner polls/authenticates any connection. The old
    /// transport remains entirely unchanged on worlds without this profile.
    pub(crate) fn install_fleet_pose(&mut self,limits:FleetWireLimits)->Result<(),String>{
        if limits.profile_id()!=self.ticket.world.profile||self.active.is_some()||self.fleet_limits.is_some()||self.clock_s!=0.0{
            return Err("foreign or already active host fleet capability".into());
        }
        self.fleet_limits=Some(limits);Ok(())
    }
    pub(crate) fn fleet_pose_capability(&self)->bool{self.fleet_limits.is_some()}
    /// With no current peer local Host may drive. A newly connected peer
    /// temporarily blocks external vehicle work until its authenticated v6
    /// subscription; never replace the real seat with a standing v3 pose.
    pub(crate) fn fleet_peer_ready(&self)->bool{
        self.fleet_limits.is_some()&&self.active.is_none_or(|(_,b)|self.fleet_lane.as_ref().is_some_and(|lane|lane.subscribed(b)))
    }
    pub(crate) fn publish_fleet_pose(&mut self,binding:SessionBinding,pose:FleetPoseFrame)->Result<bool,String>{
        let Some((id,current))=self.active else{return Ok(false);};
        if current!=binding{return Err("foreign fleet pose binding".into());}
        let Some(lane)=self.fleet_lane.as_mut() else{return Err("fleet pose capability not installed".into());};
        if !lane.subscribed(current){return Ok(false);}
        if pose.host_tick<=self.last_pose_tick{return Err("stale fleet pose host tick".into());}
        if self.last_pose_at.is_some_and(|t|self.clock_s-t+TIME_EPS<POSE_INTERVAL_S){return Ok(false);}
        self.last_pose_at=Some(self.clock_s);
        let link=&self.link;
        let queued=lane.try_publish_packet(current,pose,self.guest_movement_sequence,|bytes|Ok(link.try_send_presentation(id,bytes)))?;
        if queued{self.last_pose_tick=pose.host_tick;}
        Ok(queued)
    }
    /// Host-only authoritative presentation; guest opt-in and exact binding
    /// required. Rate/budget independent of paid frost and movement ACK lanes.
    pub fn publish_pose(
        &mut self,
        binding: SessionBinding,
        mut pose: HostPoseSnapshot,
    ) -> Result<bool, String> {
        let Some((id, current)) = self.active else {
            return Ok(false);
        };
        if current != binding {
            return Err("foreign pose session binding".into());
        }
        if self.fleet_pose_capability() || !self.pose_enabled {
            return Ok(false);
        }
        if pose.host_tick <= self.last_pose_tick
            || pose.guest_accepted_through > self.guest_movement_sequence
        {
            return Err("stale or future host pose movement frontier".into());
        }
        if self
            .last_pose_at
            .is_some_and(|t| self.clock_s - t + TIME_EPS < POSE_INTERVAL_S)
        {
            return Ok(false);
        }
        pose.sequence = self
            .pose_sequence
            .checked_add(1)
            .ok_or("pose sequence exhausted")?;
        let bytes =
            transport::encode_host(current, &HostPacket::PoseSnapshot(pose)).map_err(error)?;
        self.last_pose_at = Some(self.clock_s);
        if !self.link.try_send_presentation(id, bytes) {
            return Ok(false);
        }
        self.pose_sequence = pose.sequence;
        self.last_pose_tick = pose.host_tick;
        Ok(true)
    }
    pub fn set_peer_aim(&mut self, peer: u64, aim: Option<PeerAim>) -> Result<(), String> {
        let gate = match peer {
            HOST_PEER => &mut self.local_gate,
            GUEST_PEER => &mut self.guest_gate,
            _ => return Err("unknown Forest preview peer".into()),
        };
        // Caller updates this from authoritative simulation. Every accepted
        // connection clears old guest pose to prevent stale remote authority.
        gate.aim = aim.map(|a| (a, self.clock_s));
        Ok(())
    }
    pub fn object_replication_requested(&self) -> bool {
        self.active.is_some() && self.object_enabled
    }
    pub fn object_sent_frontier(&self) -> Option<(u64, u64)> {
        self.object_replication_requested()
            .then_some(self.object_sent)
            .flatten()
    }
    /// Existing host-only reliable bounded queue. No lossy pose channel and
    /// no payment/ground sequence. Advance only after successful enqueue.
    fn send_object_active(
        &mut self,
        id: u64,
        binding: SessionBinding,
        packet: ObjectHostPacket,
    ) -> Result<(), String> {
        let frontier = (packet.sequence(), packet.revision());
        let bytes = transport::encode_object_host(binding, &packet).map_err(error)?;
        if let Err(e) = self.link.send(id, bytes) {
            self.retire_current(e.clone());
            return Err(e);
        }
        self.object_sent = Some(frontier);
        // The real mark packet is now in the reliable queue. Optional object
        // feedback follows it; a superseded mark is never presented as current.
        self.flush_object_action_replies(id,binding,frontier.1);
        self.flush_equipment_action_replies(id,binding,frontier.1);
        self.flush_remote_breath(id,binding,frontier.1);
        Ok(())
    }
    pub fn publish_object_snapshot(
        &mut self,
        binding: SessionBinding,
        snapshot: ObjectWireSnapshot,
    ) -> Result<bool, String> {
        let Some((id, current)) = self.active else {
            return Ok(false);
        };
        if current != binding {
            return Err("foreign object session binding".into());
        }
        if !self.object_enabled {
            return Ok(false);
        }
        if self.object_sent.is_some() {
            return Err("repeated object snapshot in live session".into());
        }
        self.send_object_active(
            id,
            current,
            ObjectHostPacket::Snapshot {
                sequence: 0,
                snapshot,
            },
        )?;
        Ok(true)
    }
    pub fn publish_object_delta(
        &mut self,
        binding: SessionBinding,
        delta: ObjectWireDelta,
    ) -> Result<bool, String> {
        let Some((id, current)) = self.active else {
            return Ok(false);
        };
        if current != binding {
            return Err("foreign object session binding".into());
        }
        if !self.object_enabled {
            return Ok(false);
        }
        let (seq, revision) = self.object_sent.ok_or("object snapshot not sent")?;
        if delta.base_revision != revision {
            return Err("host object delta base revision mismatch".into());
        }
        let sequence = seq.checked_add(1).ok_or("object sequence exhausted")?;
        self.send_object_active(id, current, ObjectHostPacket::Delta { sequence, delta })?;
        Ok(true)
    }
    /// Existing authenticated presentation lane only. A blocked status queue
    /// does not displace a paid message or mutate the world. The next eligible
    /// confirmed snapshot can be sent without requiring all intervening frames.
    pub fn publish_world_time(&mut self, state: WorldTimeSnapshot, force_latest:bool) -> Result<bool, String> {
        let Some((id, binding)) = self.active else { return Ok(false); };
        if !self.world_time_enabled { return Ok(false); }
        state.validate(binding.world.profile).map_err(str::to_string)?;
        if let Some(old) = self.world_time_sent {
            old.validate_successor(state).map_err(str::to_string)?;
            if old == state || (!force_latest && state.phase_tick - old.phase_tick < 3) { return Ok(false); }
        }
        let bytes = transport::encode_host(binding, &HostPacket::WorldTimeSnapshot(state)).map_err(error)?;
        if !self.link.try_send_status(id, bytes) { return Ok(false); }
        self.world_time_sent = Some(state);
        Ok(true)
    }
    /// Reject one already authenticated but physically unadmitted socket.
    /// The listener and canonical shared frost/wallet/sequence stay alive;
    /// only the exact current connection and its presentation/input lanes end.
    pub(crate) fn reject_unadmitted_spawn(&mut self,binding:SessionBinding)->Result<(),String>{
        if binding.world!=self.ticket.world||binding.peer!=GUEST_PEER||self.active_binding()!=Some(binding){
            return Err("foreign current unadmitted guest spawn".into());
        }
        let _=self.close_current();Ok(())
    }
    fn close_current(&mut self) -> Option<SessionBinding> {
        self.paged_transfer=None;self.paged_start=None;self.paged_aux.clear();
        self.fleet_lane=None;
        self.pose_enabled=false;
        self.object_enabled = false;
        self.object_sent = None;
        self.world_time_enabled = false;
        self.world_time_sent = None;
        self.story_requested=false;self.story_attempt=None;self.reset_industry_view_binding();self.reset_industry_topology();self.action_requested=false;self.pending_object_actions.clear();self.equipment=None;self.remote_breath_binding=None;self.remote_breath_pending=None;self.remote_tools.reset_binding();
        let retired=self.active.take().map(|(id,binding)|{self.link.close(id);binding});
        self.guest_gate.aim = None;self.local_partner_heat=false;
        retired
    }
    fn retire_current(&mut self,reason:String){
        if let Some(binding)=self.close_current(){
            // At most one actual active binding. A new Connected can only be
            // admitted after pending retirement has been drained by poll.
            debug_assert!(self.pending_retirement.is_none());
            self.pending_retirement=Some((binding,reason));
        }
    }
    fn drain_retirement(&mut self,events:&mut Vec<HostEvent>){
        if let Some((binding,reason))=self.pending_retirement.take(){
            // Exact previously authorized binding, never infer from a later
            // connection. Existing ordered lifecycle consumers interpret the
            // disconnect before any newer Connected event.
            debug_assert_eq!(binding.world,self.ticket.world);
            debug_assert_eq!(binding.peer,GUEST_PEER);
            debug_assert!(self.active_binding().is_none());
            events.push(HostEvent::Disconnected(reason));
        }
    }
    fn send_active(&mut self, packet: &HostPacket) -> Result<(), String> {
        let Some((id, binding)) = self.active else {
            return Ok(());
        };
        if self.local_split_selected(){return Ok(());}
        let result = transport::encode_host(binding, packet)
            .map_err(error)
            .and_then(|bytes| self.link.send(id, bytes));
        if let Err(e)=&result {self.retire_current(e.clone());}
        result
    }
    fn paid_frontier_matches(replica:&FrostHost,economy:&ForestEconomy,compact_extended_configured:Option<bool>)->bool{
        match (replica.compact_paid_area(),economy.compact_paid_area_bits()){
            (Some(area),Some(bits))=>!economy.sandbox()&&economy.configured_heat_enabled()==compact_extended_configured.unwrap_or(false)
                &&replica.surface().is_compact()&&area.bits()==bits,
            (None,None)=>compact_extended_configured.is_none()&&!replica.surface().is_compact()&&area_matches(replica.area_m2(),economy.area()),
            _=>false,
        }
    }
    pub(crate) fn install_paged_ground_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if self.paged_enabled||self.active.is_some()||self.local_split_selected()||world!=self.ticket.world||self.compact_authority().is_none(){return Err("explicit inactive actual compact paged Host required".into());}
        self.paged_enabled=true;Ok(())
    }
    pub(crate) fn prepare_paged_ground(&mut self)->Result<bool,String>{
        let Some(base)=self.paged_start else{return Ok(false);};
        let binding=self.active_binding().ok_or("actual paged peer unavailable")?;
        if !self.paged_enabled||self.paged_transfer.is_some(){return Err("foreign current paged cut creation".into());}
        let id=self.paged_serial.checked_add(1).ok_or("paged cut serial exhausted")?;
        let sender=PagedReplicaSender::new(binding,id,base,&self.replica).map_err(error)?;let delivered=sender.meta().sequence;
        self.paged_serial=id;self.paged_start=None;self.paged_aux.clear();
        self.paged_transfer=Some(PagedHostTransfer{sender,aux_released:false,catchup:VecDeque::new(),bytes:0,overflow:false,delivered,last_send:None});Ok(true)
    }
    /// Failure of a selected same-cut auxiliary transfer revokes only the
    /// authenticated peer. The shared paid owner/listener remains available
    /// for a fresh join; no silently substituted historical snapshot.
    pub(crate) fn abort_paged_aux(&mut self,binding:SessionBinding)->Result<(),String>{
        if !self.paged_enabled||self.active_binding()!=Some(binding){return Err("foreign selected paged peer abort".into());}
        self.retire_current("Selected paged auxiliary transfer failed; peer must rejoin".into());Ok(())
    }
    pub(crate) fn paged_sender(&self)->Option<&PagedReplicaSender>{self.paged_transfer.as_ref().map(|t|&t.sender)}
    pub(crate) fn paged_ground_seal(&self)->Option<PagedFrostSeal>{self.paged_sender()?.seal()}
    pub(crate) fn take_paged_aux(&mut self)->Option<Vec<u8>>{self.paged_aux.pop_front()}
    pub(crate) fn send_paged_aux(&self,bytes:&[u8])->Result<bool,String>{
        let (id,b)=self.active.ok_or("actual paged peer unavailable")?;let seal=self.paged_ground_seal().ok_or("actual paged ground ACK unavailable")?;
        let f=PagedFrame::parse(bytes).map_err(error)?;
        if f.transfer.binding!=b||!same_cut(f.transfer,seal.transfer())||f.transfer.lane==PagedLane::Frost||f.kind==PagedKind::Ack{return Err("foreign paged auxiliary offer".into());}
        Ok(self.link.try_send_paged_reliable(id,bytes.to_vec()))
    }
    pub(crate) fn release_paged_aux(&mut self,ground:PagedTransfer)->Result<(),String>{
        let t=self.paged_transfer.as_mut().ok_or("actual paged Host cut missing")?;
        if t.sender.seal().is_none_or(|s|s.transfer()!=ground)||t.aux_released{return Err("foreign or repeated paged Host auxiliary release".into());}
        t.aux_released=true;Ok(())
    }
    pub(crate) fn paged_live(&self)->bool{self.paged_enabled&&self.active.is_some()&&self.paged_start.is_none()&&self.paged_transfer.is_none()}
    pub(crate) fn request_paged_resnapshot(&mut self)->Result<(),String>{
        if !self.paged_live(){return Err("actual live paged peer required for new cut".into());}
        let base=self.paged_last_sent;self.reset_industry_topology();self.paged_start=Some(base);Ok(())
    }
    pub(crate) fn send_paged_object_delta(&self,bytes:&[u8])->Result<bool,String>{
        let(id,b)=self.active.ok_or("actual paged peer unavailable")?;
        if !self.paged_enabled||!paged_object_delta_binding(bytes,b){return Err("foreign selected paged object delta".into());}
        if !self.paged_live(){return Ok(false);}Ok(self.link.try_send_paged_reliable(id,bytes.to_vec()))
    }
    fn tick_paged_ground(&mut self)->Result<(),String>{
        let Some((id,_))=self.active else{return Ok(());};let Some(t)=self.paged_transfer.as_mut()else{return Ok(());};
        if t.sender.seal().is_none(){
            if t.last_send.is_none_or(|at|at.elapsed()>=Duration::from_millis(250)){
                if let Some(frame)=t.sender.frame().map_err(error)?{if self.link.try_send_paged_reliable(id,frame.to_vec()){t.last_send=Some(Instant::now());}}
            }return Ok(());
        }
        if !t.aux_released{return Ok(());}
        if t.overflow{
            let base=t.delivered;self.paged_last_sent=base;self.paged_transfer=None;self.paged_aux.clear();self.paged_start=Some(base);return Ok(());
        }
        if let Some((seq,bytes))=t.catchup.front(){
            if self.link.try_send_paged_reliable(id,bytes.clone()){t.delivered=*seq;t.bytes-=bytes.len();t.catchup.pop_front();}
        }
        if t.catchup.is_empty(){self.paged_last_sent=t.delivered;self.paged_transfer=None;self.paged_aux.clear();}
        Ok(())
    }
    pub(crate) fn compact_authority(&self)->Option<&FrostHost>{
        self.replica.compact_paid_area().map(|_|&self.replica)
    }
    fn send_compact_active(&mut self,encode:impl FnOnce(SessionBinding,&FrostHost)->Result<Vec<u8>,transport::WireError>)->Result<(),String>{
        let Some((id,binding))=self.active else{return Ok(());};
        if self.local_split_selected(){return Ok(());}
        if self.paged_start.is_some(){return Ok(());} // next exact closed cut includes all meanwhile changes
        if let Some(t)=self.paged_transfer.as_mut(){
            if !t.overflow{match encode(binding,&self.replica){
                Ok(bytes) if t.catchup.len()<512&&t.bytes.checked_add(bytes.len()).is_some_and(|n|n<=PAGED_CATCHUP_BYTES)=>{
                    t.bytes+=bytes.len();t.catchup.push_back((self.replica.sequence(),bytes));
                }
                _=>{t.overflow=true;t.catchup.clear();t.bytes=0;}
            }}
            return Ok(());
        }
        if self.paged_enabled{
            // A legal paid owner mutation may exceed the old compact delta
            // envelope or encounter temporary reliable queue backpressure.
            // Never drop it or close/mislabel the authoritative frontier: a
            // fresh same-world cut includes every not-yet-delivered mutation.
            if encode(binding,&self.replica).ok().is_some_and(|bytes|self.link.try_send_paged_reliable(id,bytes)){
                self.paged_last_sent=self.replica.sequence();
            }else{
                self.request_paged_resnapshot()?;
            }
            return Ok(());
        }
        let result=encode(binding,&self.replica).map_err(error).and_then(|b|self.link.send(id,b));
        if let Err(e)=&result{self.retire_current(e.clone());}
        result
    }
    fn assert_ledger(&self, economy: &ForestEconomy) -> Result<(), String> {
        if self.profile != economy_profile(economy) {
            return Err("Forest host economy profile/mode changed during session".into());
        }
        if Self::paid_frontier_matches(&self.replica,economy,self.compact_extended_configured) {
            Ok(())
        } else {
            Err("Forest host economy/frost ledger diverged; independent heat or wrong wallet must not be mixed".into())
        }
    }
    fn finish_accepted(
        &mut self,
        delta: Arc<ReplicaDelta>,
        receipt: Option<super::replica::AreaReceipt>,
        grant: &Grant,
        economy: &mut ForestEconomy,
        peer: u64,
    ) -> Result<HostAction, String> {
        let before_balance=economy.balance();
        // One accepted positive authority receipt, one payout. Compact uses
        // the actual compensated before/after bits, never the legacy addition
        // or a correction inferred from an ACK/snapshot/recovered delta.
        let area=if let Some((actual_before,actual_after))=self.replica.current_compact_delta_frontier(&delta){
            match receipt{
                Some(r)=>{
                    if r.world()!=delta.world||r.sequence()!=delta.sequence||r.id()!=delta.accepted
                        ||r.compact_frontier().is_none_or(|(a,b)|!a.same_bits(actual_before)||!b.same_bits(actual_after)){
                        return Err("foreign compact accepted receipt".into());
                    }
                    let area=r.into_area_m2();
                    if area.to_bits()!=delta.frost.newly_thawed_m2.to_bits(){return Err("compact receipt amount mismatch".into());}
                    economy.record_compact_confirmed_receipt(area,actual_before.bits(),actual_after.bits())?;
                    area
                }
                None=>{
                    if delta.frost.newly_thawed_m2!=0.||!actual_before.same_bits(actual_after)
                        ||economy.compact_paid_area_bits()!=Some(actual_after.bits()){
                        return Err("missing actual positive compact receipt".into());
                    }
                    0.
                }
            }
        }else{
            if self.replica.compact_paid_area().is_some(){return Err("missing actual current compact delta frontier".into());}
            let area=receipt.map_or(0.,|r|r.into_area_m2());
            economy.record_area(area); // unchanged historical single payout
            area
        };
        if grant.denial.is_none() && grant.step_s>0. {
            let gate = if peer == HOST_PEER {
                &mut self.local_gate
            } else {
                &mut self.guest_gate
            };
            gate.ready_s = self.clock_s + grant.step_s;
        }
        self.assert_ledger(economy)?;
        let send_failure=if self.compact_authority().is_some(){
            self.send_compact_active(|binding,host|transport::encode_compact_confirmed_delta(binding,host,&delta)).err()
        }else{self.send_active(&HostPacket::Delta((*delta).clone())).err()};
        Ok(HostAction {
            delta: Some(delta),
            credited_m2: area,
            paid_after_m2:economy.area(),
            credited_euros:economy.balance()-before_balance,
            initiating_peer:peer,
            tool_index:grant.tool_index,
            accepted_object: grant.object.is_some(),
            accepted_configured: grant.configured.is_some()||grant.configured_activation.is_some(),
            object_changed: false,
            denial: grant.denial,
            send_failure,
            remote_accepted_breath: None,
            remote_accepted_direct: None,
        })
    }
    pub fn submit_local(
        &mut self,
        economy: &mut ForestEconomy,
        hint: DVec3,
    ) -> Result<HostAction, String> {
        self.submit_local_inner(economy, hint, &mut None)
    }

    /// Observes exactly the accepted new authoritative operation, with its
    /// pre-operation changed tiles and same-sequence post-operation surface.
    /// Observer is presentation/progression-only; the existing ledger remains
    /// the sole area-credit owner. Keep errors outside the authority callback.
    pub fn submit_local_observed(
        &mut self,
        economy: &mut ForestEconomy,
        hint: DVec3,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Result<HostAction, String> {
        self.submit_local_inner(economy, hint, &mut Some(&mut observe))
    }

    fn apply_command(
        &mut self,
        command: AuthorizedThaw,
        with_witness: bool,
    ) -> Result<(HostResult, Option<BeforeTiles>), ReplicaError> {
        if with_witness {
            self.replica.apply_with_before(command)
        } else {
            self.replica.apply(command).map(|result| (result, None))
        }
    }

    fn observe_accepted(
        &self,
        action: &HostAction,
        before: Option<BeforeTiles>,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
    ) {
        // Observe after the authoritative wallet credit, not before. The next
        // operation cannot mutate the surface until this callback returns.
        if let (Some(observer), Some(before), Some(delta)) = (observe, before, &action.delta) {
            observer(self.replica.surface(), delta, &before);
        }
    }

    fn configured_guest_token(&self,delta:&ReplicaDelta,index:usize)->Option<GuestEquipment>{
        let lane=self.equipment.as_ref()?;
        (self.guest_configured_equipment_supported()&&delta.accepted.peer==GUEST_PEER
            &&delta.world==lane.binding.world&&delta.accepted.session==lane.binding.session
            &&self.active_binding()==Some(lane.binding)&&lane.pending.is_none()
            &&usize::from(lane.equipped.index)==index&&index>=DIRECT_COUNT).then_some(lane.equipped)
    }
    fn commit_routed_object(
        &self,
        action: &mut HostAction,
        grant: &Grant,
        router: &mut Option<&mut dyn RoutedHostHeat>,
        economy: &ForestEconomy,
    ) -> Result<(), String> {
        if let Some((tool_index,pulse))=grant.configured_activation {
            let delta=action.delta.as_deref().ok_or("missing accepted configured activation")?;
            let guest_equipment=self.configured_guest_token(delta,tool_index);
            if !action.accepted_configured||action.accepted_object||grant.configured.is_some()
                ||(delta.accepted.peer!=HOST_PEER&&guest_equipment.is_none())||action.credited_m2!=0.||action.credited_euros!=0.
                ||delta.frost.newly_thawed_m2!=0.||!delta.frost.changed_tiles.is_empty()
            {return Err("configured activation unexpectedly mutated ground ledger".into());}
            let binding=SessionBinding::new(delta.world,delta.accepted.peer,delta.accepted.session).map_err(error)?;
            return router.as_deref_mut().ok_or("missing configured activation router")?
                .commit_configured_activation(AcceptedConfiguredActivation{binding,sequence:delta.accepted.sequence,source_sequence:delta.sequence,guest_equipment,tool_index,pulse},economy,self.clock_s);
        }
        if let Some((aim,pulse))=grant.configured {
            let delta=action.delta.as_deref().ok_or("missing accepted configured command")?;
            if !action.accepted_configured || action.accepted_object || action.credited_m2!=0.
                || delta.frost.newly_thawed_m2!=0. || !delta.frost.changed_tiles.is_empty()
            { return Err("configured command unexpectedly mutated ground ledger".into()); }
            let binding=SessionBinding::new(delta.world,delta.accepted.peer,delta.accepted.session)
                .map_err(error)?;
            let guest_equipment=self.configured_guest_token(delta,aim.tool_index);
            if binding.peer==GUEST_PEER&&self.guest_configured_equipment_supported()&&guest_equipment.is_none(){
                return Err("configured guest launch has no current exact equipment witness".into());
            }
            return router.as_deref_mut().ok_or("missing configured heat router")?
                .commit_configured(AcceptedConfiguredPulse{
                    binding,sequence:delta.accepted.sequence,source_sequence:delta.sequence,
                    guest_equipment,aim,pulse
                },self.replica.surface(),economy,self.clock_s);
        }
        let Some((aim, pulse)) = grant.object else {
            return Ok(());
        };
        let delta = action
            .delta
            .as_deref()
            .ok_or("missing accepted object command")?;
        if !action.accepted_object
            || action.credited_m2 != 0.
            || delta.frost.newly_thawed_m2 != 0.
            || !delta.frost.changed_tiles.is_empty()
        {
            return Err("object command unexpectedly mutated ground ledger".into());
        }
        let binding = SessionBinding::new(delta.world, delta.accepted.peer, delta.accepted.session)
            .map_err(error)?;
        let accepted = AcceptedObjectPulse {
            binding,
            sequence: delta.accepted.sequence,
            aim,
            pulse,
        };
        // If this fails, the already accepted EMPTY command is not rolled back.
        // Caller treats the error as authority fault; there is never a retry
        // of a consumed visual pulse under that accepted command ID.
        action.object_changed = router
            .as_deref_mut()
            .ok_or("missing object authority router")?
            .commit_object(accepted, self.replica.surface())?;
        Ok(())
    }
    fn submit_local_inner(
        &mut self,
        economy: &mut ForestEconomy,
        hint: DVec3,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
    ) -> Result<HostAction, String> {
        self.assert_ledger(economy)?;
        let grant = gate_grant(
            &self.local_gate,
            self.clock_s,
            self.replica.surface().radius_m(),
            economy,
            hint,
        );
        self.submit_local_grant(economy, grant, observe, &mut None)
    }
    /// Existing accepted local clock, but actual current scene resolver selects
    /// Ground or Object. The host generates its own contact hint, never a guest
    /// pose or mark claim. Callback invoked on accepted object pulse only.
    pub fn submit_local_routed_observed(
        &mut self,
        economy: &mut ForestEconomy,
        router: &mut dyn RoutedHostHeat,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Result<HostAction, String> {
        self.assert_ledger(economy)?;
        let binding =
            SessionBinding::new(self.ticket.world, HOST_PEER, self.local_session).map_err(error)?;
        let route = router.resolve(binding, self.replica.surface(), economy)?;
        let index=economy.selected_index();
        let tools_equipped=self.remote_tools.equipment().filter(|e|self.remote_host_tools_observing()&&usize::from(e.index)==index&&index<DIRECT_COUNT);
        let read=if (self.remote_host_breath_observing()&&index==0
            &&economy.tools().first().is_some_and(|t|t.id=="atem"))||tools_equipped.is_some(){
            router.local_direct_action(binding,index)
        }else{None};
        let hint = route.map_or(DVec3::Y, |r| r.aim.ground_direction);
        let grant = if route.is_none() {
            if let Some(index)=router.local_configured_no_contact(binding){
                configured_activation_grant(&self.local_gate,self.clock_s,economy,index)
            }else{routed_grant(&self.local_gate,self.clock_s,self.replica.surface().radius_m(),economy,hint,None)}
        }else{
            routed_grant(&self.local_gate,self.clock_s,self.replica.surface().radius_m(),economy,hint,route)
        };
        let action=self.submit_local_grant(economy,grant,&mut Some(&mut observe),&mut Some(&mut *router))?;
        // The real canonical grant and (if applicable) object callback have
        // completed. This is supplementary display only, never another offer.
        if let Some(read)=read{
            let revision=router.guest_action_object_revision();
            if index==0{self.publish_remote_host_breath(binding,&action,read,revision);}
            else if let Some(equipment)=tools_equipped{
                self.remote_tools.direct=local_remote_tool_event(binding,&action,read,revision,equipment,self.local_sequence,self.sequence());
            }
        }
        Ok(action)
    }
    pub(crate) fn configured_owner_now_s(&self)->f64 { self.clock_s }
    /// Real due ground receipt for a consumed authenticated configured launch.
    /// This token was constructed once by the existing zero-area frontier;
    /// ownership/current scene is checked by the session router immediately
    /// before this call. No second accepted action or cooldown update.
    pub(crate) fn commit_due_configured_ground(
        &mut self,
        economy:&mut ForestEconomy,
        accepted:AcceptedConfiguredPulse,
        center:DVec3,
        mut observe:impl FnMut(&FrostSurface,&ReplicaDelta,&BeforeTiles),
    )->Result<HostAction,String>{
        self.assert_ledger(economy)?;
        let binding=accepted.binding;
        let live=binding.world==self.ticket.world && if binding.peer==HOST_PEER {
            binding.session==self.local_session
        } else {
            binding.peer==GUEST_PEER && self.active.is_some_and(|(_,b)|b==binding)
        };
        let Some((canonical,_))=economy.server_configured_profile(accepted.aim.tool_index) else {
            return Err("unavailable due configured profile".into());
        };
        if !live || !unit(center) || accepted.sequence==0
            || accepted.guest_equipment.is_some_and(|eq|!self.guest_configured_equipment_supported()||self.guest_equipment(binding)!=Some(eq))
            || canonical.budget_m2.to_bits()!=accepted.pulse.budget_m2.to_bits()
            || canonical.reach_m.to_bits()!=accepted.pulse.reach_m.to_bits()
            || canonical.radius_m.to_bits()!=accepted.pulse.radius_m.to_bits()
        {return Err("invalid due configured authority".into());}
        // Host-local result sequence publishes the real now-changed mask and
        // paid receipt. The earlier WIRE launch sequence already consumed
        // the actor's cadence. This result is not another activation.
        let mut action=self.submit_local_grant(economy,Grant{
            heat:HostHeatGrant{center,radius_m:f64::from(canonical.radius_m),budget_m2:canonical.budget_m2},
            step_s:0.,denial:None,object:None,configured:None,configured_activation:None,tool_index:Some(accepted.aim.tool_index),
        },&mut Some(&mut observe),&mut None)?;
        action.initiating_peer=binding.peer;
        if let (Some(eq),Some(d),Some(lane))=(accepted.guest_equipment,action.delta.as_deref(),self.equipment.as_mut()){
            if lane.binding==binding&&lane.mode.configured()&&lane.equipped==eq {
                if let Some(proof)=lane.configured_launches.iter_mut().find(|p|p.command==accepted.sequence&&p.source==accepted.source_sequence&&p.equipped==eq&&p.path){
                    proof.due=Some(ConfiguredDueProof{source:d.sequence,session:d.accepted.session,command:d.accepted.sequence,changed:!d.frost.changed_tiles.is_empty()});
                }
            }
        }
        Ok(action)
    }
    /// The bridge has consumed one real current local fleet/automation offer.
    /// Reuse the canonical host command sequence, replica, paid area and
    /// broadcast. Zero step prevents another hand-tool cadence consumption.
    pub(crate) fn commit_external_ground(
        &mut self,economy:&mut ForestEconomy,center:DVec3,radius_m:f64,budget_m2:f64,
        observe:impl FnOnce(&FrostSurface,&ReplicaDelta,&BeforeTiles,&ForestEconomy),
    )->Result<HostAction,String>{
        self.assert_ledger(economy)?;
        if !unit(center)||!radius_m.is_finite()||radius_m<=0.||!budget_m2.is_finite()||budget_m2<=0. {
            return Err("invalid consumed external ground offer".into());
        }
        let sequence=self.local_sequence.checked_add(1).ok_or("Forest host command exhausted")?;
        let grant=Grant{heat:HostHeatGrant{center,radius_m,budget_m2},step_s:0.,denial:None,object:None,configured:None,configured_activation:None,tool_index:None};
        let command=AuthorizedThaw{world:self.ticket.world,id:CommandId{peer:HOST_PEER,session:self.local_session,sequence},center,radius_m,budget_m2};
        let (result,before)=self.apply_command(command,true).map_err(replica_error)?;
        let HostResult::Accepted{delta,receipt}=result else {return Err("external authority unexpectedly duplicated".into());};
        self.local_sequence=sequence;
        let action=self.finish_accepted(delta,receipt,&grant,economy,HOST_PEER)?;
        let witness=before.ok_or("accepted external command missing before witness")?;
        let delta=action.delta.as_deref().ok_or("accepted external command missing delta")?;
        observe(self.replica.surface(),delta,&witness,economy);
        Ok(action)
    }
    fn submit_local_grant(
        &mut self,
        economy: &mut ForestEconomy,
        grant: Grant,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
        router: &mut Option<&mut dyn RoutedHostHeat>,
    ) -> Result<HostAction, String> {
        if grant.denial.is_some() {
            return Ok(HostAction {
                delta: None,
                credited_m2: 0.,
                paid_after_m2:economy.area(),
                credited_euros:0.,
                initiating_peer:HOST_PEER,
                tool_index:grant.tool_index,
                accepted_object: false,
                accepted_configured: false,
                object_changed: false,
                denial: grant.denial,
                send_failure: None,
                remote_accepted_breath: None,
                remote_accepted_direct: None,
            });
        }
        let sequence = self
            .local_sequence
            .checked_add(1)
            .ok_or("Forest host command exhausted")?;
        let command = AuthorizedThaw {
            world: self.ticket.world,
            id: CommandId {
                peer: HOST_PEER,
                session: self.local_session,
                sequence,
            },
            center: grant.heat.center,
            radius_m: grant.heat.radius_m,
            budget_m2: grant.heat.budget_m2,
        };
        let (result, before) = self
            .apply_command(command, observe.is_some())
            .map_err(replica_error)?;
        let HostResult::Accepted { delta, receipt } = result else {
            return Err("Forest local command unexpectedly duplicated".into());
        };
        self.local_sequence = sequence;
        let mut action = self.finish_accepted(delta, receipt, &grant, economy, HOST_PEER)?;
        self.observe_accepted(&action, before, observe);
        self.commit_routed_object(&mut action, &grant, router, economy)?;
        Ok(action)
    }
    fn connected(&mut self, id: u64) -> Result<SessionBinding, String> {
        self.fleet_lane=None;
        if let Some((old, _)) = self.active.take() {
            self.link.close(old);
        }
        let session = self
            .last_guest_session
            .checked_add(1)
            .ok_or("Forest guest session exhausted")?;
        self.replica
            .authorize_session(GUEST_PEER, session)
            .map_err(replica_error)?;
        self.last_guest_session = session;
        let binding = SessionBinding::new(self.ticket.world, GUEST_PEER, session).map_err(error)?;
        self.active = Some((id, binding));
        self.fleet_lane=self.fleet_limits.clone().map(|limits|HostFleetLane::new(binding,limits)).transpose()?;
        self.guest_movement_sequence = 0;
        self.pose_enabled = false;
        self.object_enabled = false;
        self.object_sent = None;
        self.world_time_enabled = false;
        self.world_time_sent = None;
        self.story_requested=false;self.story_attempt=None;self.reset_industry_view_binding();self.reset_industry_topology();self.action_requested=false;self.pending_object_actions.clear();self.equipment=None;self.remote_breath_binding=None;self.remote_breath_pending=None;self.remote_tools.reset_binding();
        self.pose_sequence = 0;
        self.last_pose_tick = 0;
        self.last_pose_at = None;
        self.guest_gate.aim = None;self.local_partner_heat=false;self.local_partner_action_sequence=0;
        self.hd_combined_topology.last_mutation=0;self.paged_transfer=None;self.paged_start=None;self.paged_aux.clear();self.paged_last_sent=0;
        if self.paged_enabled{self.paged_start=Some(0);return Ok(binding);}
        if self.local_split_selected(){
            self.object_enabled=true;self.world_time_enabled=true;
            if let Some(lane)=self.fleet_lane.as_mut(){lane.subscribe(binding,transport::FleetSubscription::SubscribeHostFleetPose)?;}
            if !self.equipment_supported{return Err("local partner requires configured equipment lane".into());}
            self.equipment=Some(HostEquipmentState::new(binding,self.equipment_mode));return Ok(binding);
        }
        if self.compact_authority().is_some(){
            self.send_compact_active(|binding,host|transport::encode_compact_welcome(binding,host,transport::COMPACT_WIRE_FROST_LIMITS))?;
        }else{
            let packet = transport::welcome_packet(&self.replica, binding).map_err(error)?;
            self.send_active(&packet)?;
        }
        Ok(binding)
    }
    fn incoming(
        &mut self,
        id: u64,
        bytes: &[u8],
        economy: &mut ForestEconomy,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
        router: &mut Option<&mut dyn RoutedHostHeat>,
    ) -> Result<Option<HostEvent>, String> {
        let Some((active, binding)) = self.active else {
            return Ok(None);
        };
        if id != active {
            return Ok(None);
        }
        if paging::is_paged_frame(bytes){
            if !self.paged_enabled{return Err("unsolicited selected paged Host traffic".into());}
            let frame=PagedFrame::parse(bytes).map_err(error)?;
            if frame.transfer.binding!=binding||frame.kind!=PagedKind::Ack{return Err("foreign paged Host acknowledgement".into());}
            let Some(t)=self.paged_transfer.as_mut()else{return Ok(None);};
            if !same_cut(frame.transfer,t.sender.transfer()){return Ok(None);}
            if frame.transfer.lane==PagedLane::Frost{if t.sender.acknowledge(bytes).map_err(error)?{t.last_send=None;}}
            else if t.sender.seal().is_some()&&!t.aux_released&&!self.paged_aux.iter().any(|b|b==bytes){
                if self.paged_aux.len()>=PAGED_AUX_QUEUE{return Err("paged auxiliary acknowledgement queue full".into());}self.paged_aux.push_back(bytes.to_vec());
            }
            return Ok(None);
        }
        if transport::is_compact_frost_frame(bytes){
            if self.compact_authority().is_none(){return Err("unsolicited compact paid lane on historical authority".into());}
            self.assert_ledger(economy)?;
            let request=transport::decode_compact_resume_request(binding,bytes).map_err(error)?;
            self.reset_industry_view_binding();self.reset_industry_topology();
            if self.paged_enabled{self.paged_transfer=None;self.paged_aux.clear();self.paged_start=Some(request.after_sequence());return Ok(None);}
            self.send_compact_active(|binding,host|transport::encode_compact_resync_snapshot(binding,host,&request,transport::COMPACT_WIRE_FROST_LIMITS))?;
            return Ok(None);
        }
        if transport::is_remote_host_breath_frame(bytes){
            if transport::decode_remote_host_breath_request(binding,bytes).is_ok(){
                let reply=if self.remote_breath_supported{RemoteHostBreathReply::Ready}else{RemoteHostBreathReply::Unsupported};
                if let Ok(bytes)=transport::encode_remote_host_breath_reply(binding,reply){
                    if self.link.try_send_remote_breath(id,bytes)&&self.remote_breath_supported{
                        self.remote_breath_binding=Some(binding);
                    }
                }
            }
            return Ok(None); // optional packet is never a heat request
        }
        if transport::is_remote_host_tools_frame(bytes){
            if transport::decode_remote_host_tools_request(binding,bytes).is_ok(){
                let reply=if self.remote_tools.supported{RemoteHostToolsReply::Ready}else{RemoteHostToolsReply::Unsupported};
                if let Ok(bytes)=transport::encode_remote_host_tools_reply(binding,reply){
                    if self.link.try_send_remote_tools(id,bytes)&&self.remote_tools.supported{
                        self.remote_tools.binding=Some(binding);
                    }
                }
            }return Ok(None);
        }
        if transport::is_hd_combined_quiesce_frame(bytes){
            if !self.hd_combined_topology.mutation_enabled{return Err("unsolicited V23 paid-topology acknowledgement".into());}
            let q=transport::decode_hd_combined_quiesce_ack(binding,bytes).map_err(error)?;
            self.hd_combined_topology.accept_quiesce_ack(binding,q);return Ok(None);
        }
        if transport::is_hd_combined_dynamic_frame(bytes){
            if !self.hd_combined_topology.selected{return Err("unsolicited combined dynamic Guest message".into());}
            match transport::decode_hd_combined_dynamic_guest_message(binding,bytes).map_err(error)?{
                transport::HdCombinedDynamicGuestMessage::Ack(f)=>self.hd_combined_topology.accept_dynamic_ack(binding,f),
                transport::HdCombinedDynamicGuestMessage::Revoke(f)=>{
                    if self.hd_combined_topology.offer==Some((binding,f.challenge))&&self.hd_combined_topology.dynamic_known(f){self.reset_industry_topology();}
                }
            }return Ok(None);
        }
        if transport::is_hd_combined_topology_frame(bytes){
            if !self.hd_combined_topology.selected{return Err("unsolicited combined HD topology message".into());}
            match transport::decode_hd_combined_topology_guest_message(binding,bytes).map_err(error)?{
                transport::HdCombinedTopologyGuestMessage::Ack(c)=>self.hd_combined_topology.accept_ack(binding,c),
                transport::HdCombinedTopologyGuestMessage::Revoke(c)=>{
                    if self.hd_combined_topology.offer==Some((binding,c)){self.reset_industry_topology();}
                }
            }return Ok(None); // an ACK is never a grant or heat/equipment command
        }
        if transport::is_industry_topology_frame(bytes){
            if !self.industry_topology.selected{return Err("unsolicited mandatory industry topology message".into());}
            match transport::decode_industry_topology_guest_message(binding,bytes).map_err(error)?{
                transport::IndustryTopologyGuestMessage::Ack(c)=>self.industry_topology.accept_ack(binding,c),
                transport::IndustryTopologyGuestMessage::Revoke(c)=>{
                    if self.industry_topology.offer==Some((binding,c)){self.reset_industry_topology();}
                }
            }return Ok(None);
        }
        if transport::is_action_reply(bytes)||transport::is_equipment_reply(bytes){return Ok(None);}
        if transport::is_equipment_frame(bytes){return self.incoming_equipment(id,binding,bytes,economy,observe,router);}
        if transport::is_action_frame(bytes){
            return self.incoming_action(id,binding,bytes,economy,observe,router);
        }
        if transport::is_industry_view_frame(bytes){
            if self.industry_view_supported&&self.world_time_enabled
                &&transport::decode_industry_view_request(binding,bytes).is_ok(){
                self.industry_view_requested=true;
            }
            return Ok(None); // no Guest industry command, purchase or receipt
        }
        if transport::is_any_story_host_frame(bytes){return Ok(None);}
        if transport::is_story_request(bytes){
            // Optional unsupported/malformed presentation cannot disrupt the
            // authoritative frost connection. No guest story payload exists.
            if self.story_supported&&transport::decode_story_request(binding,bytes).is_ok(){self.story_requested=true;}
            return Ok(None);
        }
        if transport::is_fleet_frame(bytes){
            let lane=self.fleet_lane.as_mut().ok_or("unsolicited fleet subscribe on legacy world")?;
            lane.accept_subscription_packet(binding,bytes)?;
            return Ok(None);
        }
        let request = transport::decode_guest(binding, bytes).map_err(error)?;
        let retired=self.hd_combined_topology.retired_mutation_controls(binding)||self.paged_enabled&&!self.paged_live();
        if !self.industry_topology_control_ready(binding)&&!retired&&matches!(*request.request(),GuestRequest::Movement(_)|GuestRequest::Heat(_)){
            return Err("mandatory industry topology not granted; Guest controls refused".into());
        }
        if self.fleet_pose_capability()&&!self.fleet_peer_ready()
            &&matches!(*request.request(),GuestRequest::Movement(_)|GuestRequest::Heat(_)) {
            return Err("fleet world requires authenticated v6 pose subscription before controls".into());
        }
        if (self.action_requested||self.equipment.is_some())&&matches!(*request.request(),GuestRequest::Heat(_)){
            return Err("V8 guest action negotiated; legacy heat is not a fallback".into());
        }
        match *request.request() {
            GuestRequest::EnableObjectReplication => {
                self.object_enabled = true;
                Ok(None)
            }
            GuestRequest::EnableWorldTimeReplication => {
                self.world_time_enabled = true;
                Ok(None)
            }
            GuestRequest::EnablePoseReplication => {
                if self.fleet_pose_capability(){return Err("fleet-enabled world requires v6 pose subscription; no v3 seated fallback".into());}
                self.pose_enabled = true;
                Ok(None)
            }
            GuestRequest::Movement(intent) => {
                if intent.sequence <= self.guest_movement_sequence {
                    self.send_active(&HostPacket::MovementAck {
                        accepted_through: self.guest_movement_sequence,
                    })?;
                    return Ok(None);
                }
                if self.guest_movement_sequence.checked_add(1) != Some(intent.sequence) {
                    return Err("Forest guest movement sequence gap".into());
                }
                self.send_active(&HostPacket::MovementAck {
                    accepted_through: intent.sequence,
                })?;
                self.guest_movement_sequence = intent.sequence;
                // Reliable old input can precede the ACK. Preserve its exact
                // ordered ingress frontier but retire every movement/look bit.
                let intent=if retired{transport::GuestMovementIntent{forward:0.,right:0.,sprint:false,crouch:false,jump_pressed:false,yaw_rad:0.,pitch_rad:0.,..intent}}else{intent};
                Ok(Some(HostEvent::Movement { binding, intent }))
            }
            GuestRequest::Resume { after_sequence } => {
                if self.compact_authority().is_some(){return Err("compact Host requires actual V12 resync request".into());}
                let packets = transport::recovery_packets(&self.replica, binding, after_sequence)
                    .map_err(error)?;
                for packet in packets {
                    self.send_active(&packet)?;
                }
                Ok(None)
            }
            GuestRequest::Heat(GuestHeatIntent {
                target_direction, ..
            }) => {
                self.assert_ledger(economy)?;
                let hint = DVec3::from_array(target_direction);
                let mut resolution_error = None;
                let grant = if retired{denied(hint,HeatDenial::NoTrustedContact)}else if let Some(router) = router.as_deref_mut() {
                    match router.resolve(binding, self.replica.surface(), economy) {
                        Ok(route) => routed_grant(
                            &self.guest_gate,
                            self.clock_s,
                            self.replica.surface().radius_m(),
                            economy,
                            hint,
                            route,
                        ),
                        Err(e) => {
                            // An already accepted retry still gets its existing
                            // authoritative ACK even if current scene is gone.
                            // New commands fail closed and never grant a mark.
                            resolution_error = Some(e);
                            denied(hint, HeatDenial::InvalidPose)
                        }
                    }
                } else {
                    gate_grant(
                        &self.guest_gate,
                        self.clock_s,
                        self.replica.surface().radius_m(),
                        economy,
                        hint,
                    )
                };
                // The verified request only gets the host-calculated values.
                let command = request
                    .authorize_heat(|_, _| Ok(grant.heat))
                    .map_err(error)?;
                let (result, before) = self
                    .apply_command(command, observe.is_some())
                    .map_err(replica_error)?;
                match result {
                    HostResult::Accepted { delta, receipt } => {
                        let mut action =
                            self.finish_accepted(delta, receipt, &grant, economy, GUEST_PEER)?;
                        self.observe_accepted(&action, before, observe);
                        if let Some(e) = resolution_error {
                            return Err(e);
                        }
                        self.commit_routed_object(&mut action, &grant, router, economy)?;
                        Ok(Some(HostEvent::Heat(action)))
                    }
                    HostResult::Duplicate { accepted_through } => {
                        let packet = HostPacket::Ack {
                            accepted_through,
                            host_sequence: self.replica.sequence(),
                        };
                        self.send_active(&packet)?;
                        Ok(Some(HostEvent::Duplicate { accepted_through }))
                    }
                }
            }
        }
    }
    /// Only the actual routed local Host Hauch (not external/fleet/robot,
    /// configured due, guest action, denial or a raw input) may publish this.
    fn publish_remote_host_breath(&mut self,local:SessionBinding,action:&HostAction,read:DirectActionRead,revision:Option<u64>){
        let Some((id,binding))=self.active else{return;};
        if !self.remote_host_breath_observing()||local.world!=binding.world||local.peer!=HOST_PEER
            ||local.session!=self.local_session||action.initiating_peer!=HOST_PEER||action.tool_index!=Some(0)
            ||action.denial.is_some()||action.send_failure.is_some()||action.accepted_configured{return;}
        let Some(delta)=action.delta.as_deref()else{return;};
        if delta.world!=local.world||delta.accepted.peer!=HOST_PEER||delta.accepted.session!=local.session
            ||delta.accepted.sequence!=self.local_sequence||delta.sequence!=self.sequence(){return;}
        let contact=match read.contact{
            ActionContact::Ground{point_body,normal_body,..} if !action.accepted_object=>{
                let changed=action.credited_m2>0.;
                if changed!=(delta.frost.newly_thawed_m2>0.){return;}
                ActionContact::Ground{point_body,normal_body,changed}
            }
            ActionContact::Object{point_body,normal_body,..} if action.accepted_object=>{
                let Some(revision)=revision else{return;};
                if action.credited_m2!=0.||action.credited_euros!=0.||delta.frost.newly_thawed_m2!=0.
                    ||!delta.frost.changed_tiles.is_empty(){return;}
                ActionContact::Object{point_body,normal_body,revision,changed:action.object_changed}
            }
            _=>return, // local no-contact is not yet a real accepted direct command
        };
        let event=RemoteHostBreath{host_session:local.session,command_sequence:delta.accepted.sequence,
            source_sequence:delta.sequence,ray:read.ray,contact};
        if event.validate().is_err(){return;}
        self.try_remote_host_breath(id,binding,event,Instant::now());
    }
    fn try_remote_host_breath(&mut self,id:u64,binding:SessionBinding,event:RemoteHostBreath,seen:Instant){
        if !self.remote_host_breath_observing()||self.active!=Some((id,binding))||event.host_session!=self.local_session
            ||event.source_sequence>self.sequence()||seen.elapsed()>ACTION_PROOF_AGE{return;}
        if let ActionContact::Object{revision,..}=event.contact{
            if !self.object_enabled{return;}
            match self.object_sent{
                Some((_,sent)) if sent>revision=>return,
                Some((_,sent)) if sent==revision=>{},
                _=>{self.remote_breath_pending=Some((binding,event,seen));return;}
            }
        }
        if let Ok(bytes)=transport::encode_remote_host_breath_reply(binding,RemoteHostBreathReply::Observed(event)){
            let _=self.link.try_send_remote_breath(id,bytes);
        }
    }
    fn flush_remote_breath(&mut self,id:u64,binding:SessionBinding,revision:u64){
        let Some((current,event,seen))=self.remote_breath_pending.take()else{return;};
        if current!=binding||seen.elapsed()>ACTION_PROOF_AGE{return;}
        if let ActionContact::Object{revision:needed,..}=event.contact{
            if needed==revision{self.try_remote_host_breath(id,binding,event,seen);}
            else if needed>revision{self.remote_breath_pending=Some((current,event,seen));}
        }
    }
    fn try_action_decision(&mut self,id:u64,binding:SessionBinding,decision:GuestActionDecision){
        if let ActionOutcome::Accepted{contact:ActionContact::Object{revision,..},..}=decision.outcome{
            if !self.object_enabled{return;}
            match self.object_sent{
                Some((_,sent)) if sent>revision=>return,
                Some((_,sent)) if sent==revision=>{},
                _=>{
                    if self.pending_object_actions.len()==ACTION_REPLY_SLOTS{self.pending_object_actions.pop_front();}
                    self.pending_object_actions.push_back(decision);return;
                }
            }
        }
        if let Ok(bytes)=transport::encode_action_reply(binding,HostActionReply::Decision(decision)){
            let _=self.link.try_send_action_reply(id,bytes);
        }
    }
    fn flush_object_action_replies(&mut self,id:u64,binding:SessionBinding,revision:u64){
        let pending=std::mem::take(&mut self.pending_object_actions);
        for decision in pending{
            if let ActionOutcome::Accepted{contact:ActionContact::Object{revision:needed,..},..}=decision.outcome{
                if needed==revision{self.try_action_decision(id,binding,decision);}
                else if needed>revision{self.pending_object_actions.push_back(decision);}
            }
        }
    }
    fn try_equipment_decision(&mut self,id:u64,binding:SessionBinding,decision:EquipmentActionDecision){
        let Some(lane)=self.equipment.as_mut().filter(|e|e.binding==binding)else{return;};
        if let EquipmentActionOutcome::Accepted{contact:ActionContact::Object{revision,..},..}=decision.outcome{
            if !self.object_enabled{return;}
            match self.object_sent{
                Some((_,sent)) if sent>revision=>return,Some((_,sent)) if sent==revision=>{},
                _=>{if lane.pending_object_actions.len()==ACTION_REPLY_SLOTS{lane.pending_object_actions.pop_front();}
                    lane.pending_object_actions.push_back(decision);return;}
            }
        }
        if let Ok(bytes)=transport::encode_equipment_reply_for(binding,lane.mode,HostEquipmentReply::Decision(decision)){
            let _=self.link.try_send_action_reply(id,bytes);
        }
    }
    /// Optional V10 observation only, called by the existing queue owner after
    /// successful authoritative dispatch and reliable object publication.
    /// A valid admitted launch, exact queue identity and real due proof must
    /// exist; loss or congestion cannot retry a consumed effect or alter pay.
    pub(crate) fn publish_guest_configured_lifecycle(&mut self,binding:SessionBinding,event:ConfiguredLifecycle)->bool{
        let Some((id,current))=self.active else{return false;};
        if current!=binding||event.validate().is_err()||event.owner_now_s>self.clock_s+TIME_EPS
            ||event.launch.source_sequence>self.sequence(){return false;}
        let source=self.sequence();let sent=self.object_sent;let object_enabled=self.object_enabled;
        let Some(lane)=self.equipment.as_mut().filter(|l|l.binding==binding&&l.mode.configured()&&l.equipped==event.launch.equipped&&l.serial>0)else{return false;};
        let Some(at)=lane.configured_launches.iter().position(|p|p.command==event.launch.command_sequence
            &&p.source==event.launch.source_sequence&&p.equipped==event.launch.equipped)else{return false;};
        let p=&mut lane.configured_launches[at];
        let terminal=match event.phase{
            ConfiguredLifecyclePhase::ActivationOnly if !p.path&&p.started.is_none()=>true,
            ConfiguredLifecyclePhase::Started{..} if p.path&&p.started.is_none()=>{p.started=Some(event);false}
            phase if p.path=>{
                let Some(start)=p.started.filter(|s|s.launch==event.launch&&event.owner_now_s>=s.owner_now_s)else{return false;};
                let ConfiguredLifecyclePhase::Started{due_owner_s,..}=start.phase else{return false;};
                if !matches!(phase,ConfiguredLifecyclePhase::Cancelled)&&event.owner_now_s<due_owner_s{return false;}
                match phase{
                    ConfiguredLifecyclePhase::Ground{source_sequence,receipt_session,receipt_command,changed,..} if source_sequence<=source
                        &&p.due==Some(ConfiguredDueProof{source:source_sequence,session:receipt_session,command:receipt_command,changed})=>{},
                    ConfiguredLifecyclePhase::Object{source_sequence,object_revision,..} if source_sequence<=source&&object_enabled
                        &&sent.is_some_and(|(_,rev)|rev==object_revision)=>{},
                    ConfiguredLifecyclePhase::NoContact|ConfiguredLifecyclePhase::Cancelled=>{},
                    _=>return false,
                }
                true
            }
            _=>return false,
        };
        if terminal{lane.configured_launches.remove(at);}
        transport::encode_equipment_reply_for(binding,lane.mode,HostEquipmentReply::ConfiguredLifecycle(event)).ok()
            .is_some_and(|bytes|self.link.try_send_action_reply(id,bytes))
    }
    /// Existing configured owner time, never an advancing guest simulation
    /// clock. Coalesced bounded optical status after real owner dispatch.
    pub(crate) fn publish_guest_configured_clock(&mut self)->bool{
        let Some((id,binding))=self.active else{return false;};
        let clock=ConfiguredClock{source_sequence:self.sequence(),owner_now_s:self.clock_s};
        let Some(lane)=self.equipment.as_mut().filter(|l|l.binding==binding&&l.mode.configured()&&l.serial>0)else{return false;};
        if lane.clock_sent_at.is_some_and(|t|t.elapsed()<CONFIGURED_CLOCK_INTERVAL){return false;}
        lane.clock_sent_at=Some(Instant::now());
        transport::encode_equipment_reply_for(binding,lane.mode,HostEquipmentReply::ConfiguredClock(clock)).ok()
            .is_some_and(|bytes|self.link.try_send_action_reply(id,bytes))
    }
    fn flush_equipment_action_replies(&mut self,id:u64,binding:SessionBinding,revision:u64){
        let Some(lane)=self.equipment.as_mut().filter(|e|e.binding==binding)else{return;};
        let pending=std::mem::take(&mut lane.pending_object_actions);
        for decision in pending{
            if let EquipmentActionOutcome::Accepted{contact:ActionContact::Object{revision:needed,..},..}=decision.outcome{
                if needed==revision{self.try_equipment_decision(id,binding,decision);}
                else if needed>revision{if let Some(lane)=self.equipment.as_mut(){lane.pending_object_actions.push_back(decision);}}
            }
        }
    }
    fn incoming_equipment(&mut self,id:u64,binding:SessionBinding,bytes:&[u8],economy:&mut ForestEconomy,
        observe:&mut Option<&mut dyn FnMut(&FrostSurface,&ReplicaDelta,&BeforeTiles)>,
        router:&mut Option<&mut dyn RoutedHostHeat>)->Result<Option<HostEvent>,String>{
        let mode=transport::equipment_wire_mode(bytes).ok_or("foreign equipment format")?;
        let request=transport::decode_equipment_request_for(binding,mode,bytes).map_err(error)?;
        if request.request()==GuestEquipmentRequest::Subscribe{
            if !self.equipment_supported||mode!=self.equipment_mode||mode.configured()&&!economy.configured_heat_enabled(){
                if let Ok(bytes)=transport::encode_equipment_reply_for(binding,mode,HostEquipmentReply::Unsupported){let _=self.link.try_send_action_reply(id,bytes);}
            }else{
                let lane=self.equipment.get_or_insert_with(||HostEquipmentState::new(binding,mode));
                if lane.binding!=binding{return Err("foreign V9 equipment binding".into());}lane.refresh=true;
            }
            return Ok(None);
        }
        let retired=self.hd_combined_topology.retired_mutation_controls(binding)||self.paged_enabled&&!self.paged_live();
        if !self.industry_topology_control_ready(binding)&&!retired&&!matches!(request.request(),GuestEquipmentRequest::Refresh){
            return Err("mandatory industry topology not granted; Guest equipment order/activation refused".into());
        }
        let lane=self.equipment.as_mut().filter(|e|e.binding==binding&&e.mode==mode&&e.serial>0).ok_or("equipment capability not negotiated/ready")?;
        match request.request(){
            GuestEquipmentRequest::Refresh=>{lane.refresh=true;return Ok(None);}
            GuestEquipmentRequest::Shop(order)=>{lane.queue(order)?;return Ok(None);}
            _=>{}
        }
        let GuestEquipmentRequest::Activate{equipped,hint,..}=request.request()else{return Err("invalid V9 activation".into());};
        let pending=lane.pending.is_some();let stale=lane.equipped!=equipped;
        if self.fleet_pose_capability()&&!self.fleet_peer_ready(){return Err("V9 requires current v6 pose subscriber".into());}
        self.assert_ledger(economy)?;
        let index=usize::from(equipped.index);
        let hint_dir=match hint{ActionHint::NoEligible=>DVec3::Y,ActionHint::EligibleDirection(d)=>DVec3::from_array(d)};
        let configured=mode.configured()&&index>=DIRECT_COUNT;
        let(route,read,configured_read)=if !retired&&!pending&&!stale{
            if let Some(router)=router.as_deref_mut(){match router.resolve(binding,self.replica.surface(),economy){
                Ok(route)=>(route,router.guest_equipment_action(binding,index),if configured{router.guest_configured_action(binding,equipped)}else{None}),
                Err(_)=>(None,None,None),
            }}else{(None,None,None)}
        }else{(None,None,None)};
        // A shop order cannot authorize a different mount mid-poll. Its real
        // mutation is deferred until the Host frame tail, so old input denies.
        let grant=if retired{denied(hint_dir,HeatDenial::NoTrustedContact)}else if pending||stale{denied(hint_dir,HeatDenial::UnownedTool)}else if configured{
            match(route,configured_read,hint){
                (None,Some(ConfiguredGuestRead::NoContact),_)=>configured_guest_activation(&self.guest_gate,self.clock_s,economy,index),
                (Some(route),Some(ConfiguredGuestRead::Contact),ActionHint::EligibleDirection(_)) if route.kind==HeatRouteKind::Configured&&route.aim.tool_index==index=>
                    routed_grant(&self.guest_gate,self.clock_s,self.replica.surface().radius_m(),economy,hint_dir,Some(route)),
                (Some(_),Some(ConfiguredGuestRead::Contact),ActionHint::NoEligible)=>denied(hint_dir,HeatDenial::WrongAim),
                _=>denied(hint_dir,HeatDenial::NoTrustedContact),
            }
        }else{match(route,read,hint){
            (None,Some(DirectActionRead{contact:ActionContact::NoContact(_),..}),_)=>direct_equipment_activation(&self.guest_gate,self.clock_s,economy,index),
            (Some(route),Some(read),ActionHint::EligibleDirection(_)) if route.aim.tool_index==index&&matches!((route.kind,read.contact),
                (HeatRouteKind::Ground,ActionContact::Ground{..})|(HeatRouteKind::Object,ActionContact::Object{..}))=>
                    routed_grant(&self.guest_gate,self.clock_s,self.replica.surface().radius_m(),economy,hint_dir,Some(route)),
            (Some(_),Some(_),ActionHint::NoEligible)=>denied(hint_dir,HeatDenial::WrongAim),
            _=>denied(hint_dir,HeatDenial::NoTrustedContact),
        }};
        let command=request.authorize(grant.heat).map_err(error)?;
        let(result,before)=self.apply_command(command,observe.is_some()).map_err(replica_error)?;
        match result{
            HostResult::Duplicate{accepted_through}=>{self.send_active(&HostPacket::Ack{accepted_through,host_sequence:self.replica.sequence()})?;
                Ok(Some(HostEvent::Duplicate{accepted_through}))}
            HostResult::Accepted{delta,receipt}=>{
                let mut action=self.finish_accepted(delta,receipt,&grant,economy,GUEST_PEER)?;
                self.observe_accepted(&action,before,observe);self.commit_routed_object(&mut action,&grant,router,economy)?;
                if action.send_failure.is_none(){
                    // The actual configured callback already consumed its
                    // one canonical zero-area token. Do not send a direct hit.
                    if configured&&action.accepted_configured&&action.denial.is_none(){
                        if let (Some(d),Some(lane))=(action.delta.as_deref(),self.equipment.as_mut()){
                            lane.note_configured(d.accepted.sequence,d.sequence,equipped,grant.configured.is_some());
                        }
                    }
                    let outcome=if stale{Some(EquipmentActionOutcome::StaleEquipment)}else if pending{Some(EquipmentActionOutcome::ShopPending)}
                        else if let Some(d)=action.denial{Some(EquipmentActionOutcome::Denied(wire_denial(d)))}else if configured{None}else{read.and_then(|r|{
                            let contact=match r.contact{
                                ActionContact::Ground{point_body,normal_body,..}=>ActionContact::Ground{point_body,normal_body,changed:action.credited_m2>0.},
                                ActionContact::Object{point_body,normal_body,..}=>ActionContact::Object{point_body,normal_body,changed:action.object_changed,
                                    revision:router.as_deref()?.guest_action_object_revision()?},
                                ActionContact::NoContact(kind)=>{
                                    if action.credited_m2!=0.||action.credited_euros!=0.||action.accepted_object||action.accepted_configured{return None;}
                                    ActionContact::NoContact(kind)
                                }
                            };Some(EquipmentActionOutcome::Accepted{ray:r.ray,contact})
                        })};
                    if let(Some(outcome),Some(delta),Some((current_id,current_binding)))=(outcome,action.delta.as_deref(),self.active){
                        if (current_id,current_binding)==(id,binding){
                            let decision=EquipmentActionDecision{command_sequence:delta.accepted.sequence,
                                source_sequence:delta.sequence,equipped,outcome};
                            // Same real committed outcome, independent of capacity
                            // of the optional presentation reply lane. Bind the
                            // exact actual stable configured catalogue row too.
                            if economy.tools().get(index).is_some_and(|tool|tool.supported
                                &&EQUIPMENT_IDS.get(index).is_some_and(|id|tool.id==*id)){
                                action.remember_remote_accepted_direct(binding,mode,decision);
                            }
                            if let EquipmentActionOutcome::Accepted{ray,contact}=outcome{
                                if economy.tools().first().is_some_and(|t|t.id=="atem"){
                                    action.remember_remote_accepted_breath(binding,Some(equipped),ray,contact);
                                }
                            }
                            self.try_equipment_decision(id,binding,decision);
                        }
                    }
                }
                Ok(Some(HostEvent::Heat(action)))
            }
        }
    }
    fn incoming_action(&mut self,id:u64,binding:SessionBinding,bytes:&[u8],economy:&mut ForestEconomy,
        observe:&mut Option<&mut dyn FnMut(&FrostSurface,&ReplicaDelta,&BeforeTiles)>,
        router:&mut Option<&mut dyn RoutedHostHeat>)->Result<Option<HostEvent>,String>{
        let request=transport::decode_action_request(binding,bytes).map_err(error)?;
        let retired=self.hd_combined_topology.retired_mutation_controls(binding)||self.paged_enabled&&!self.paged_live();
        if !self.industry_topology_control_ready(binding)&&!retired&&matches!(request.request(),GuestActionRequest::Activate{..}){
            return Err("mandatory industry topology not granted; Guest action refused".into());
        }
        let GuestActionRequest::Activate{hint,..}=request.request() else{
            let response=if self.action_supported{self.action_requested=true;HostActionReply::Ready}else{HostActionReply::Unsupported};
            if let Ok(bytes)=transport::encode_action_reply(binding,response){let _=self.link.try_send_action_reply(id,bytes);}
            return Ok(None);
        };
        if !self.action_supported||!self.action_requested||self.fleet_pose_capability()&&!self.fleet_peer_ready(){
            return Err("non-negotiated V8 guest action".into());
        }
        self.assert_ledger(economy)?;
        let hint_dir=match hint{ActionHint::NoEligible=>DVec3::Y,ActionHint::EligibleDirection(d)=>DVec3::from_array(d)};
        let (route,read)=if retired{(None,None)}else if let Some(router)=router.as_deref_mut(){
            match router.resolve(binding,self.replica.surface(),economy){
                Ok(route)=>(route,router.guest_direct_action(binding)),Err(_)=>(None,None),
            }
        }else{(None,None)};
        let grant=match (route,read,hint){
            (None,Some(DirectActionRead{contact:ActionContact::NoContact(_),..}),_)=>
                direct_guest_activation(&self.guest_gate,self.clock_s,economy),
            (Some(route),Some(read),ActionHint::EligibleDirection(_)) if route.aim.tool_index==0&&matches!((route.kind,read.contact),
                (HeatRouteKind::Ground,ActionContact::Ground{..})|(HeatRouteKind::Object,ActionContact::Object{..}))=>
                routed_grant(&self.guest_gate,self.clock_s,self.replica.surface().radius_m(),economy,hint_dir,Some(route)),
            (Some(_),Some(_),ActionHint::NoEligible)=>denied(hint_dir,HeatDenial::WrongAim),
            _=>denied(hint_dir,HeatDenial::NoTrustedContact),
        };
        let command=request.authorize(grant.heat).map_err(error)?;
        let(result,before)=self.apply_command(command,observe.is_some()).map_err(replica_error)?;
        match result{
            HostResult::Duplicate{accepted_through}=>{
                self.send_active(&HostPacket::Ack{accepted_through,host_sequence:self.replica.sequence()})?;
                Ok(Some(HostEvent::Duplicate{accepted_through}))
            }
            HostResult::Accepted{delta,receipt}=>{
                let mut action=self.finish_accepted(delta,receipt,&grant,economy,GUEST_PEER)?;
                self.observe_accepted(&action,before,observe);
                self.commit_routed_object(&mut action,&grant,router,economy)?;
                // Optional decision only after same accepted delta and actual
                // object commit. Never rollback or close due to reply congestion.
                if action.send_failure.is_none(){
                    let outcome=if let Some(denial)=action.denial{Some(ActionOutcome::Denied(wire_denial(denial)))}else{
                        read.and_then(|r|{
                            let contact=match r.contact{
                                ActionContact::Ground{point_body,normal_body,..}=>ActionContact::Ground{point_body,normal_body,changed:action.credited_m2>0.},
                                ActionContact::Object{point_body,normal_body,..}=>ActionContact::Object{point_body,normal_body,changed:action.object_changed,
                                    revision:router.as_deref()?.guest_action_object_revision()?},
                                ActionContact::NoContact(kind)=>{
                                    if action.credited_m2!=0.||action.credited_euros!=0.||action.accepted_object||action.accepted_configured{return None;}
                                    ActionContact::NoContact(kind)
                                }
                            };
                            Some(ActionOutcome::Accepted{ray:r.ray,contact})
                        })
                    };
                    if let(Some(outcome),Some(delta),Some((current_id,current_binding)))=(outcome,action.delta.as_deref(),self.active){
                        if current_id==id&&current_binding==binding{
                            let decision=GuestActionDecision{command_sequence:delta.accepted.sequence,
                                source_sequence:delta.sequence,outcome};
                            if let ActionOutcome::Accepted{ray,contact}=outcome{
                                if economy.tools().first().is_some_and(|t|t.id=="atem"){
                                    action.remember_remote_accepted_breath(binding,None,ray,contact);
                                }
                            }
                            self.try_action_decision(id,binding,decision);
                        }
                    }
                }
                Ok(Some(HostEvent::Heat(action)))
            }
        }
    }
    /// Main/Bevy update. No socket wait or blocking send. Limits frame count
    /// and bytes per tick (one large bounded snapshot/recovery is indivisible
    /// until streaming is implemented). Server time is trusted local dt only.
    pub fn poll(&mut self, dt_s: f64, economy: &mut ForestEconomy) -> Vec<HostEvent> {
        self.poll_inner(dt_s, economy, &mut None, &mut None)
    }

    /// In a batched socket poll this observer runs synchronously for each
    /// accepted command before processing the next one. A later overlapping
    /// command therefore cannot replace the post-operation evidence. Recovery,
    /// replay, rejects and duplicate acknowledgements never trigger it.
    pub fn poll_observed(
        &mut self,
        dt_s: f64,
        economy: &mut ForestEconomy,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Vec<HostEvent> {
        self.poll_inner(dt_s, economy, &mut Some(&mut observe), &mut None)
    }

    /// Authenticated routed heat uses exactly the existing clock, sequences,
    /// and one reliable socket poll. The resolver is invoked for each decoded
    /// heat intent on the current host surface; it never receives the hint.
    pub fn poll_routed_observed(
        &mut self,
        dt_s: f64,
        economy: &mut ForestEconomy,
        router: &mut dyn RoutedHostHeat,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Vec<HostEvent> {
        self.poll_inner(dt_s, economy, &mut Some(&mut observe), &mut Some(router))
    }
    fn poll_inner(
        &mut self,
        dt_s: f64,
        economy: &mut ForestEconomy,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
        router: &mut Option<&mut dyn RoutedHostHeat>,
    ) -> Vec<HostEvent> {
        let mut events = Vec::new();
        // A peer-only abort outside poll cannot be lost just because the
        // old socket was removed before the worker delivered Closed.
        self.drain_retirement(&mut events);
        if !dt_s.is_finite() || dt_s < 0.0 || !(self.clock_s + dt_s).is_finite() {
            events.push(HostEvent::Error("invalid Forest server time".into()));
            return events;
        }
        self.clock_s += dt_s;
        if let Err(e) = self.assert_ledger(economy) {
            let _=self.close_current();
            events.push(HostEvent::Error(e));
            return events;
        }
        let mut bytes = 0;
        let mut drained = false;
        for _ in 0..MAX_POLL_EVENTS {
            let Some(event) = self.link.event() else {
                drained = true;
                break;
            };
            match event {
                NetEvent::Connected(id) => match self.connected(id) {
                    Ok(b) => events.push(HostEvent::Connected(b)),
                    Err(e) => {
                        self.link.close(id);
                        let _=self.close_current();
                        // Error already retires an admitted physical peer in
                        // the normal lifecycle; never queue a second event.
                        self.pending_retirement=None;
                        events.push(HostEvent::Error(e));
                    }
                },
                NetEvent::Packet(id, frame) => {
                    bytes += frame.size;
                    match self.incoming(id, &frame.bytes, economy, observe, router) {
                        Ok(Some(event)) => events.push(event),
                        Ok(None) => {}
                        Err(e) => {
                            let _=self.close_current();
                            self.pending_retirement=None; // already handled by Error below
                            events.push(HostEvent::Error(e));
                        }
                    }
                }
                NetEvent::Closed(id, reason) => {
                    if self.active.is_some_and(|(active, _)| active == id) {
                        self.retire_current(reason);
                    }
                }
                NetEvent::Fault(reason) => {
                    self.dead_reported=true;
                    let _=self.close_current();self.pending_retirement=None;
                    events.push(HostEvent::Error(reason));
                }
            }
            self.drain_retirement(&mut events);
            if bytes >= MAX_POLL_BYTES {
                break;
            }
        }
        if let Err(e)=self.tick_paged_ground(){
            // Paging only transfers existing canonical bytes. Failure is a
            // peer retirement, not a new paid owner/ledger failure.
            self.retire_current(format!("Paged ground transfer failed: {e}"));
            self.drain_retirement(&mut events);
        }
        if self.local_split_selected()&&std::mem::take(&mut self.local_partner_heat){
            if let Some((id,binding))=self.active.filter(|(_,b)|self.industry_topology_control_ready(*b)){
                if let Some((equipped,mode))=self.equipment.as_ref().filter(|l|l.serial>0&&l.pending.is_none()).map(|l|(l.equipped,l.mode)){
                    if self.clock_s+TIME_EPS>=self.guest_gate.ready_s{
                        // Only the actual shared Host router supplies this local aim.
                        // Ordinary V10 command independently validates the real route again.
                        let hint=router.as_deref_mut().and_then(|r|r.resolve(binding,self.replica.surface(),economy).ok())
                            .map(|r|r.map_or(ActionHint::NoEligible,|r|ActionHint::EligibleDirection(r.aim.ground_direction.to_array())));
                        if let Some(hint)=hint{
                            let result=(||->Result<Option<HostEvent>,String>{
                                let sequence=self.local_partner_action_sequence.checked_add(1).ok_or("local partner action exhausted")?;
                                let packet=transport::encode_equipment_request_for(binding,mode,GuestEquipmentRequest::Activate{sequence,equipped,hint}).map_err(error)?;
                                let event=self.incoming_equipment(id,binding,&packet,economy,observe,router)?;
                                self.local_partner_action_sequence=sequence;Ok(event)
                            })();
                            match result{Ok(Some(event))=>events.push(event),Ok(None)=>{},Err(e)=>{let _=self.close_current();self.pending_retirement=None;events.push(HostEvent::Error(e));}}
                        }
                    }
                }
            }
        }
        self.drain_retirement(&mut events);
        if drained && !self.link.alive() && !self.dead_reported {
            self.dead_reported = true;
            let _=self.close_current();
            events.push(HostEvent::Error("Forest local host worker stopped".into()));
        }
        events
    }
}

#[derive(Clone,Copy)]
struct AppliedActionProof{command:u64,source:u64,ground_changed:bool,received:Instant}
#[derive(Clone,Copy)]
struct AppliedRemoteBreathProof{host_session:u64,command:u64,source:u64,ground_changed:bool,empty:bool,received:Instant}
#[derive(Clone,Copy)]
struct AppliedEquipmentProof{proof:AppliedActionProof,equipped:GuestEquipment}
#[derive(Default)]
struct GuestRemoteTools{
    opted:bool,requested:bool,ready:bool,unsupported:bool,request_at:Option<Instant>,
    current:Option<(RemoteHostToolStamp,Instant)>,frontier:Option<RemoteHostToolStamp>,
    // Retain last observed finite configured owner time even between other
    // selected tools. Reset only for an actual new authenticated binding.
    configured_owner_frontier:Option<f64>,
    proofs:VecDeque<AppliedRemoteBreathProof>,start_consumed:u64,serial_consumed:u64,
    flights:VecDeque<(RemoteHostToolEquipment,RemoteHostConfiguredLaunch,f64,Instant)>,
}
impl GuestRemoteTools{
    fn reset_binding(&mut self){let opted=self.opted;*self=Self{opted,..Self::default()};}
    fn clear_visual(&mut self){self.current=None;self.proofs.clear();self.flights.clear();}
    fn proof(&self,session:u64,command:u64,source:u64)->Option<AppliedRemoteBreathProof>{
        self.proofs.iter().find(|p|p.host_session==session&&p.command==command&&p.source==source&&p.received.elapsed()<=ACTION_PROOF_AGE).copied()
    }
    fn consume_proof(&mut self,session:u64,command:u64,source:u64){
        self.proofs.retain(|p|!(p.host_session==session&&p.command==command&&p.source==source));
    }
    fn accept(&mut self,frame:RemoteHostToolsFrame,source:u64,revision:Option<u64>)->Option<RemoteHostToolsFrame>{
        frame.validate().ok()?;let stamp=frame.stamp;
        if stamp.source_sequence>source||stamp.configured_owner_s().is_some_and(|now|
            self.configured_owner_frontier.is_some_and(|prior|now<prior)){return None;}
        let mut new_frame=true;
        if let Some(old)=self.frontier{
            if old.host_session!=stamp.host_session||stamp.generation<old.generation||stamp.source_sequence<old.source_sequence
                ||stamp.confirmed_frame<old.confirmed_frame||(old.generation==stamp.generation&&old.index!=stamp.index)
                ||(old.confirmed_frame==stamp.confirmed_frame&&old!=stamp){return None;}
            new_frame=stamp.confirmed_frame>old.confirmed_frame;
            if old.generation!=stamp.generation{self.flights.clear();}
        }
        if self.current.is_none_or(|(_,at)|at.elapsed()>ACTION_PROOF_AGE){self.flights.clear();}
        if let Some(now)=stamp.configured_owner_s(){self.configured_owner_frontier=Some(now);}
        self.frontier=Some(stamp);self.current=Some((stamp,Instant::now()));
        self.proofs.retain(|p|p.received.elapsed()<=ACTION_PROOF_AGE);
        self.flights.retain(|(_,_,_,at)|at.elapsed()<=Duration::from_secs(8));
        let mut filtered=RemoteHostToolsFrame{stamp,events:[None;REMOTE_TOOLS_EVENT_SLOTS]};
        if !new_frame{return Some(filtered);}
        let mut n=0;
        for event in frame.events.into_iter().flatten(){
            let accepted=match event{
                RemoteHostToolEvent::Direct{command_sequence,source_sequence,contact,..}=>{
                    if source_sequence<=self.start_consumed{continue;}
                    let Some(p)=self.proof(stamp.host_session,command_sequence,source_sequence)else{continue;};
                    let valid=match contact{
                        ActionContact::Ground{changed,..}=>changed==p.ground_changed&&(!changed||!p.empty),
                        ActionContact::Object{revision:r,..}=>!p.ground_changed&&p.empty&&revision==Some(r),_=>false,
                    };
                    if valid{self.start_consumed=source_sequence;self.consume_proof(stamp.host_session,command_sequence,source_sequence);}valid
                }
                RemoteHostToolEvent::Configured{equipment,launch,owner_now_s,phase}=>{
                    match phase{
                        ConfiguredLifecyclePhase::Started{..}|ConfiguredLifecyclePhase::ActivationOnly=>{
                            if launch.source_sequence<=self.start_consumed||launch.serial<=self.serial_consumed{continue;}
                            let Some(p)=self.proof(stamp.host_session,launch.command_sequence,launch.source_sequence)else{continue;};
                            if p.ground_changed||!p.empty{continue;}
                            self.start_consumed=launch.source_sequence;self.serial_consumed=launch.serial;
                            self.consume_proof(stamp.host_session,launch.command_sequence,launch.source_sequence);
                            if let ConfiguredLifecyclePhase::Started{due_owner_s,..}=phase{
                                if self.flights.len()>=ACTION_PROOF_SLOTS{self.flights.pop_front();}
                                self.flights.push_back((equipment,launch,due_owner_s,Instant::now()));
                            }true
                        }
                        _=>{
                            let Some(i)=self.flights.iter().position(|(e,l,_,_)|*e==equipment&&*l==launch)else{continue;};
                            let Some((_,_,due,_))=self.flights.remove(i)else{continue;};
                            if !matches!(phase,ConfiguredLifecyclePhase::Cancelled)&&owner_now_s<due{continue;}
                            match phase{
                                ConfiguredLifecyclePhase::Ground{source_sequence,receipt_session,receipt_command,changed,..}=>{
                                    let valid=self.proof(receipt_session,receipt_command,source_sequence).is_some_and(|p|
                                        source_sequence>launch.source_sequence&&changed==p.ground_changed&&(!changed||!p.empty));
                                    if valid{self.consume_proof(receipt_session,receipt_command,source_sequence);}valid
                                }
                                ConfiguredLifecyclePhase::Object{source_sequence,object_revision,..}=>source_sequence>=launch.source_sequence&&revision==Some(object_revision),
                                ConfiguredLifecyclePhase::NoContact|ConfiguredLifecyclePhase::Cancelled=>true,_=>false,
                            }
                        }
                    }
                }
            };
            if accepted{filtered.events[n]=Some(event);n+=1;}
        }Some(filtered)
    }
}
struct GuestEquipmentState{
    snapshot:Option<EquipmentSnapshot>,snapshot_at:Option<Instant>,request_at:Option<Instant>,requested:bool,unsupported:bool,
    next_order:u64,pending:Option<(EquipmentOrder,Instant)>,last_result:Option<EquipmentOrderResult>,
    last_action:Option<GuestEquipmentRequest>,sent:VecDeque<(u64,GuestEquipment)>,
    proofs:VecDeque<AppliedEquipmentProof>,consumed:u64,
    configured_flights:VecDeque<ConfiguredLifecycle>,due_proofs:VecDeque<ConfiguredDueProof>,configured_clock:Option<(ConfiguredClock,Instant)>,
}
impl GuestEquipmentState{
    fn clear_configured(&mut self){self.configured_flights.clear();self.due_proofs.clear();self.configured_clock=None;}
}
impl Default for GuestEquipmentState{fn default()->Self{Self{snapshot:None,snapshot_at:None,request_at:None,requested:false,unsupported:false,
    next_order:1,pending:None,last_result:None,last_action:None,sent:VecDeque::new(),proofs:VecDeque::new(),consumed:0,
    configured_flights:VecDeque::new(),due_proofs:VecDeque::new(),configured_clock:None}}}
#[derive(Default)]
struct GuestIndustryTopology{
    selected:bool,last_serial:u64,
    offer:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
    packet:Option<transport::IndustryTopologyOffer>,
    ack:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
    grant:Option<(SessionBinding,transport::IndustryTopologyChallenge)>,
}
impl GuestIndustryTopology{
    fn clear(&mut self){self.offer=None;self.packet=None;self.ack=None;self.grant=None;}
    fn ready(&self,binding:Option<SessionBinding>)->bool{
        !self.selected||self.grant.is_some_and(|(b,c)|binding==Some(b)&&self.offer==Some((b,c))&&self.ack==Some((b,c)))
    }
    fn accept_offer(&mut self,packet:transport::IndustryTopologyOffer){
        let b=packet.binding();let c=packet.challenge();
        if self.selected&&c.serial>self.last_serial{
            self.clear();self.last_serial=c.serial;self.offer=Some((b,c));self.packet=Some(packet);
        }
    }
    fn accept_grant(&mut self,binding:SessionBinding,c:transport::IndustryTopologyChallenge){
        if self.selected&&self.offer==Some((binding,c))&&self.ack==Some((binding,c)){self.grant=Some((binding,c));}
    }
}
/// Current exact V17 offer/packet; never a local industry owner. No ACK
/// sender or Grant acceptance can be enabled by an unproved raw Offer.
#[derive(Default)]
struct GuestHdCombinedTopology{
    selected:bool,last_serial:u64,mutation_enabled:bool,last_mutation:u64,
    quiesce:Option<(SessionBinding,transport::HdCombinedQuiesce,bool)>,
    offer:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    packet:Option<transport::HdCombinedTopologyOffer>,
    ack:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    grant:Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>,
    dynamic:Option<transport::HdCombinedDynamicFrame>,dynamic_ack:Option<transport::HdCombinedDynamicFrontier>,dynamic_ack_at:Option<Instant>,
    dynamic_retired:Option<transport::HdCombinedDynamicFrame>,
}
impl GuestHdCombinedTopology{
    fn clear(&mut self){
        if let Some(last)=self.dynamic.take(){self.dynamic_retired=Some(last);}
        self.dynamic_ack=None;self.dynamic_ack_at=None;self.offer=None;self.packet=None;self.ack=None;self.grant=None;self.quiesce=None;
    }
    fn ready(&self,binding:Option<SessionBinding>)->bool{
        self.selected&&self.quiesce.is_none()&&self.grant.is_some_and(|(b,c)|binding==Some(b)&&self.offer==Some((b,c))&&self.ack==Some((b,c))
            &&self.dynamic_ack.is_some_and(|f|f.challenge==c))
    }
    fn accept_grant(&mut self,b:SessionBinding,c:transport::HdCombinedTopologyChallenge){
        if self.selected&&self.offer==Some((b,c))&&self.ack==Some((b,c))&&self.dynamic_ack.is_some_and(|f|f.challenge==c){self.grant=Some((b,c));}
    }
    fn accept_dynamic(&mut self,p:transport::HdCombinedDynamicFrame)->Result<(),String>{
        if !self.selected||self.offer!=Some((p.binding(),p.frontier().challenge)){return Ok(());}
        if let Some(old)=self.dynamic.as_ref(){if !old.accept_same_lease_successor(&p).map_err(error)?{return Ok(());}}
        else if let Some(old)=self.dynamic_retired.as_ref(){
            if p.frontier().frame<=old.frontier().frame{return Ok(());}
            old.accept_rebound_successor(&p).map_err(error)?;
        }
        self.dynamic=Some(p);Ok(())
    }
    fn accept_offer(&mut self,p:transport::HdCombinedTopologyOffer){
        let b=p.binding();let c=p.challenge();
        if self.selected&&c.serial>self.last_serial{self.clear();self.last_serial=c.serial;self.offer=Some((b,c));self.packet=Some(p);}
    }
    fn accept_quiesce(&mut self,b:SessionBinding,q:transport::HdCombinedQuiesce)->bool{
        if !self.mutation_enabled||q.serial<=self.last_mutation||self.offer!=Some((b,q.challenge))||!self.ready(Some(b)){return false;}
        self.clear();self.last_mutation=q.serial;self.quiesce=Some((b,q,false));true
    }
}
#[derive(Resource)]
pub struct PreviewCoopGuest {
    link: Link,
    ticket: JoinTicket,
    binding: Option<SessionBinding>,
    replica: Option<FrostGuest>,
    // Immutable locally selected shape, never inferred from untrusted bytes.
    compact_shape:Option<(f64,u32)>,
    last_session: u64,
    next_sequence: u64,
    last_heat: Option<GuestRequest>,
    action_opted:bool,action_ready:bool,action_unsupported:bool,
    action_subscribe_at:Option<Instant>,action_subscribe_sent:bool,last_action:Option<GuestActionRequest>,
    action_proofs:VecDeque<AppliedActionProof>,action_consumed:u64,
    equipment_opted:bool,equipment_mode:EquipmentWireMode,equipment:GuestEquipmentState,
    remote_breath_opted:bool,remote_breath_requested:bool,remote_breath_ready:bool,remote_breath_unsupported:bool,
    remote_breath_request_at:Option<Instant>,remote_breath_proofs:VecDeque<AppliedRemoteBreathProof>,remote_breath_consumed:u64,
    remote_tools:GuestRemoteTools,
    last_movement: Option<GuestRequest>,
    next_movement: u64,
    movement_acked: u64,
    pose_requested: bool,
    fleet_limits:Option<FleetWireLimits>,
    fleet_lane:Option<GuestFleetLane>,
    object_requested: bool,
    object_received: Option<(u64, u64)>,
    world_time_requested: bool,
    world_time_current: Option<(SessionBinding, WorldTimeSnapshot)>,
    // Never displayed after binding loss; retained only to reject rollback
    // on a later authenticated same-world rejoin.
    world_time_frontier: Option<WorldTimeSnapshot>,
    story_opted:bool,
    industry_view_supported:bool,industry_view_opted:bool,
    industry_view_request_at:Option<Instant>,industry_view_received:Option<transport::IndustryViewPacket>,
    industry_topology:GuestIndustryTopology,
    hd_combined_topology:GuestHdCombinedTopology,
    paged_enabled:bool,paged_transfer:Option<PagedTransfer>,paged_receiver:Option<PagedReplicaReceiver>,paged_completed:Option<PagedReplicaCompleted>,
    paged_aux:VecDeque<Vec<u8>>,paged_object_deltas:VecDeque<Vec<u8>>,paged_ground_deltas:VecDeque<(Arc<ReplicaDelta>,BeforeTiles,FrostSurface)>,
    paged_initial:bool,paged_recovered_event:bool,
    story_request_at:Option<Instant>,
    story_received:Option<(SessionBinding,u64,Vec<u8>)>,
    confirmed_pose: Option<HostPoseSnapshot>,
    recovering: bool,
    dead_reported: bool,
    explicitly_disconnected: bool,
}
impl PreviewCoopGuest {
    pub fn connect(ticket: JoinTicket) -> Result<Self, String> {
        Self::connect_selected(ticket,None)
    }
    pub(crate) fn connect_compact(ticket:JoinTicket,radius_m:f64,face_resolution:u32)->Result<Self,String>{
        // Validate the actual independently selected shape before starting
        // any socket; no populated surface or wallet is created.
        let _=FrostSurface::new_compact(radius_m,face_resolution)?;
        Self::connect_selected(ticket,Some((radius_m,face_resolution)))
    }
    fn connect_selected(ticket:JoinTicket,compact_shape:Option<(f64,u32)>)->Result<Self,String>{
        Ok(Self {
            link: spawn_guest_socket(ticket)?,
            ticket,
            binding: None,
            replica: None,
            compact_shape,
            last_session: 0,
            next_sequence: 1,
            last_heat: None,
            action_opted:false,action_ready:false,action_unsupported:false,
            action_subscribe_at:None,action_subscribe_sent:false,last_action:None,action_proofs:VecDeque::new(),action_consumed:0,
            equipment_opted:false,equipment_mode:EquipmentWireMode::DirectV9,equipment:GuestEquipmentState::default(),
            remote_breath_opted:false,remote_breath_requested:false,remote_breath_ready:false,remote_breath_unsupported:false,
            remote_breath_request_at:None,remote_breath_proofs:VecDeque::new(),remote_breath_consumed:0,
            remote_tools:GuestRemoteTools::default(),
            last_movement: None,
            next_movement: 1,
            movement_acked: 0,
            pose_requested: false,
            fleet_limits:None,
            fleet_lane:None,
            object_requested: false,
            object_received: None,
            world_time_requested: false,
            world_time_current: None,
            world_time_frontier: None,
            story_opted:false,story_request_at:None,story_received:None,
            industry_view_supported:false,industry_view_opted:false,industry_view_request_at:None,industry_view_received:None,
            industry_topology:GuestIndustryTopology::default(),
            hd_combined_topology:GuestHdCombinedTopology::default(),
            paged_enabled:false,paged_transfer:None,paged_receiver:None,paged_completed:None,paged_aux:VecDeque::new(),paged_object_deltas:VecDeque::new(),paged_ground_deltas:VecDeque::new(),
            paged_initial:false,paged_recovered_event:false,
            confirmed_pose: None,
            recovering: false,
            dead_reported: false,
            explicitly_disconnected: false,
        })
    }
    pub(crate) fn install_fleet_pose(&mut self,limits:FleetWireLimits)->Result<(),String>{
        if limits.profile_id()!=self.ticket.world.profile||self.binding.is_some()||self.replica.is_some()||self.fleet_limits.is_some(){
            return Err("foreign or already active guest fleet capability".into());
        }
        self.fleet_limits=Some(limits);Ok(())
    }
    pub(crate) fn fleet_pose_capability(&self)->bool{self.fleet_limits.is_some()}
    pub(crate) fn install_guest_action_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()||self.action_opted||self.equipment_opted{
            return Err("foreign or already active V8 guest activation".into());
        }
        self.action_opted=true;Ok(())
    }
    fn reset_action_binding(&mut self){
        self.action_ready=false;self.action_unsupported=false;self.action_subscribe_at=None;self.action_subscribe_sent=false;
        self.last_action=None;self.action_proofs.clear();self.action_consumed=0;self.equipment=GuestEquipmentState::default();
        self.remote_breath_requested=false;self.remote_breath_ready=false;self.remote_breath_unsupported=false;self.remote_breath_request_at=None;
        self.remote_breath_proofs.clear();self.remote_breath_consumed=0;
        self.remote_tools.reset_binding();
    }
    pub(crate) fn install_remote_host_breath(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()||self.remote_breath_opted{
            return Err("foreign or already active V11 Guest observation".into());
        }
        self.remote_breath_opted=true;Ok(())
    }
    pub(crate) fn remote_host_breath_opted(&self)->bool{self.remote_breath_opted}
    pub(crate) fn remote_host_breath_ready(&self)->bool{
        self.remote_breath_opted&&self.remote_breath_ready&&!self.recovering&&self.binding.is_some()
    }
    pub(crate) fn remote_host_breath_unsupported(&self)->bool{
        self.remote_breath_opted&&self.remote_breath_unsupported&&self.binding.is_some()
    }
    pub(crate) fn request_remote_host_breath(&mut self)->Result<(),String>{
        if !self.remote_breath_opted||self.remote_breath_ready||self.remote_breath_unsupported||self.recovering
            ||self.replica.is_none()||self.remote_breath_request_at.is_some_and(|t|t.elapsed()<ACTION_SUBSCRIBE_INTERVAL){return Ok(());}
        let Some(binding)=self.binding else{return Ok(());};
        self.remote_breath_request_at=Some(Instant::now());
        let bytes=transport::encode_remote_host_breath_request(binding,RemoteHostBreathRequest::Subscribe).map_err(error)?;
        if self.link.try_send_remote_breath(1,bytes){self.remote_breath_requested=true;}Ok(())
    }
    pub(crate) fn install_remote_host_tools(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()||self.remote_tools.opted{
            return Err("foreign or already active V13 Guest observation".into());
        }self.remote_tools.opted=true;Ok(())
    }
    pub(crate) fn remote_host_tools_opted(&self)->bool{self.remote_tools.opted}
    pub(crate) fn remote_host_tools_ready(&self)->bool{self.remote_tools.opted&&self.remote_tools.ready&&!self.recovering&&self.binding.is_some()}
    pub(crate) fn remote_host_tools_unsupported(&self)->bool{self.remote_tools.opted&&self.remote_tools.unsupported&&self.binding.is_some()}
    pub(crate) fn remote_host_tool_stamp(&self)->Option<(SessionBinding,RemoteHostToolStamp)>{
        if !self.remote_host_tools_ready(){return None;}
        let(stamp,at)=self.remote_tools.current?;
        (at.elapsed()<=ACTION_PROOF_AGE&&stamp.source_sequence<=self.sequence()?).then_some((self.binding?,stamp))
    }
    pub(crate) fn request_remote_host_tools(&mut self)->Result<(),String>{
        if !self.remote_tools.opted||self.remote_tools.ready||self.remote_tools.unsupported||self.recovering
            ||self.replica.is_none()||self.remote_tools.request_at.is_some_and(|t|t.elapsed()<ACTION_SUBSCRIBE_INTERVAL){return Ok(());}
        let Some(binding)=self.binding else{return Ok(());};self.remote_tools.request_at=Some(Instant::now());
        let bytes=transport::encode_remote_host_tools_request(binding,RemoteHostToolsRequest::Subscribe).map_err(error)?;
        if self.link.try_send_remote_tools(1,bytes){self.remote_tools.requested=true;}Ok(())
    }
    pub(crate) fn install_guest_equipment(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()||self.action_opted||self.equipment_opted{
            return Err("foreign or already active V9 equipment capability".into());}
        self.equipment_opted=true;Ok(())
    }
    pub(crate) fn install_guest_configured_equipment(&mut self,world:WorldIdentity)->Result<(),String>{
        self.install_guest_equipment(world)?;self.equipment_mode=EquipmentWireMode::ConfiguredV10;Ok(())
    }
    pub(crate) fn configured_equipment_opted(&self)->bool{self.equipment_opted&&self.equipment_mode.configured()}
    pub(crate) fn confirmed_configured_clock(&self)->Option<ConfiguredClock>{
        if !self.configured_equipment_opted()||self.recovering||self.binding.is_none(){return None;}
        let(c,at)=self.equipment.configured_clock?;
        (at.elapsed()<=ACTION_PROOF_AGE&&c.source_sequence<=self.sequence()?).then_some(c)
    }
    pub(crate) fn equipment_opted(&self)->bool{self.equipment_opted}
    pub(crate) fn equipment_unsupported(&self)->bool{self.equipment_opted&&self.equipment.unsupported&&self.binding.is_some()}
    pub(crate) fn equipment_snapshot(&self)->Option<&EquipmentSnapshot>{
        if !self.equipment_opted||self.recovering||self.binding.is_none()||self.equipment.unsupported
            ||self.equipment.snapshot_at.is_none_or(|t|t.elapsed()>Duration::from_secs(5)){return None;}
        self.equipment.snapshot.as_ref().filter(|s|self.sequence().is_some_and(|v|s.source_sequence<=v))
    }
    pub(crate) fn equipment_pending(&self)->Option<EquipmentOrder>{self.equipment.pending.map(|(order,_)|order)}
    /// Real async requests, never speculative local ownership/selection. A
    /// read/retry on the reliable queue is bounded and does not close merely
    /// because its enqueue is full. Same shop op ID on retry.
    pub(crate) fn request_equipment_snapshot(&mut self)->Result<(),String>{
        if !self.equipment_opted||self.equipment.unsupported||self.recovering||self.replica.is_none(){return Ok(());}
        let Some(binding)=self.binding else{return Ok(());};
        if let Some((order,at))=self.equipment.pending{
            if self.industry_topology_control_ready()&&at.elapsed()>=ACTION_SUBSCRIBE_INTERVAL{
                let bytes=transport::encode_equipment_request_for(binding,self.equipment_mode,GuestEquipmentRequest::Shop(order)).map_err(error)?;
                // Attempt rate is bounded even when the reliable queue is full.
                self.equipment.pending=Some((order,Instant::now()));let _=self.link.try_send_equipment_read(1,bytes);
            }
        }
        if self.equipment.request_at.is_some_and(|t|t.elapsed()<ACTION_SUBSCRIBE_INTERVAL){return Ok(());}
        self.equipment.request_at=Some(Instant::now());
        let request=if self.equipment.snapshot.is_some(){GuestEquipmentRequest::Refresh}else{GuestEquipmentRequest::Subscribe};
        let bytes=transport::encode_equipment_request_for(binding,self.equipment_mode,request).map_err(error)?;
        if self.link.try_send_equipment_read(1,bytes){self.equipment.requested=true;}
        Ok(())
    }
    pub(crate) fn send_equipment_order(&mut self,kind:EquipmentOrderKind,index:usize)->Result<u64,String>{
        self.require_industry_topology_control()?;
        if self.equipment.pending.is_some(){return Err("V9 shop order already pending".into());}
        let snapshot=*self.equipment_snapshot().ok_or("V9 catalogue not ready")?;
        if !self.equipment_mode.allows(index)||snapshot.offer(index).is_none(){return Err("equipment tool unavailable".into());}
        let binding=self.binding.ok_or("V9 missing current binding")?;
        let sequence=self.equipment.next_order;
        let next=sequence.checked_add(1).ok_or("V9 shop sequence exhausted")?;
        let order=EquipmentOrder{sequence,expected_generation:snapshot.equipped.generation,index:index as u8,kind};
        let bytes=transport::encode_equipment_request_for(binding,self.equipment_mode,GuestEquipmentRequest::Shop(order)).map_err(error)?;
        self.link.send(1,bytes)?;
        self.equipment.next_order=next;self.equipment.pending=Some((order,Instant::now()));Ok(sequence)
    }
    pub(crate) fn send_equipment_action(&mut self,hint:ActionHint)->Result<u64,String>{
        self.require_industry_topology_control()?;
        if self.equipment.pending.is_some(){return Err("V9 shop selection pending".into());}
        let snapshot=*self.equipment_snapshot().ok_or("V9 equipment not ready")?;
        if self.equipment.sent.len()>=ACTION_PROOF_SLOTS{return Err("V9 action backpressure".into());}
        let binding=self.binding.ok_or("V9 missing current binding")?;
        let sequence=self.next_sequence;let next=sequence.checked_add(1).ok_or("Forest guest command sequence exhausted")?;
        let request=GuestEquipmentRequest::Activate{sequence,equipped:snapshot.equipped,hint};
        self.link.send(1,transport::encode_equipment_request_for(binding,self.equipment_mode,request).map_err(error)?)?;
        self.next_sequence=next;self.equipment.last_action=Some(request);self.equipment.sent.push_back((sequence,snapshot.equipped));Ok(sequence)
    }
    fn incoming_equipment_reply(&mut self,binding:SessionBinding,bytes:&[u8])->Option<GuestEvent>{
        if !self.equipment_opted||self.recovering||!self.equipment.requested{return None;}
        match transport::decode_equipment_reply_for(binding,self.equipment_mode,bytes).ok()?{
            HostEquipmentReply::Unsupported if self.equipment.snapshot.is_none()=>{self.equipment.unsupported=true;None}
            HostEquipmentReply::Snapshot(snapshot) if !self.equipment.unsupported=>{
                if snapshot.source_sequence>self.sequence()?||self.equipment.snapshot.is_some_and(|old|!snapshot.successor(old)){return None;}
                // Reject invented/foreign operation results even from a
                // malformed optional status. One actual pending exact request.
                let mut completed=None;
                if let Some(result)=snapshot.last_order{
                    if result.order.sequence>=self.equipment.next_order{return None;}
                    if let Some((pending,_))=self.equipment.pending{
                        if result.order.sequence==pending.sequence{
                            if result.order!=pending{return None;}completed=Some(result);
                        }else if self.equipment.last_result!=Some(result){return None;}
                    }else if self.equipment.last_result!=Some(result){return None;}
                }else if self.equipment.last_result.is_some(){return None;}
                if let Some(old)=self.equipment.snapshot{
                    if let Some(result)=completed{
                        if result.order.expected_generation!=old.equipped.generation{return None;}
                        match result.outcome{
                            EquipmentOrderOutcome::Denied(_) if snapshot.equipped!=old.equipped=>return None,
                            EquipmentOrderOutcome::Granted{purchased,equipped}=>{
                                let index=usize::from(result.order.index);
                                let expected=if result.order.kind==EquipmentOrderKind::Purchase{old.equipped}else{
                                    let generation=if old.equipped.index!=result.order.index{old.equipped.generation.checked_add(1)?}else{old.equipped.generation};
                                    GuestEquipment{index:result.order.index,generation}
                                };
                                if equipped!=expected||snapshot.equipped!=expected||!snapshot.owned(index)||(purchased&&old.owned(index)){return None;}
                            }
                            _=>{}
                        }
                    }else if snapshot.equipped!=old.equipped{return None;}
                }else if snapshot.equipped!=GuestEquipment::initial(){return None;}
                if self.equipment.snapshot.is_some_and(|old|old.equipped!=snapshot.equipped){self.equipment.clear_configured();}
                self.equipment.snapshot=Some(snapshot);self.equipment.snapshot_at=Some(Instant::now());
                if let Some(result)=completed{
                    self.equipment.pending=None;self.equipment.last_result=Some(result);
                    return Some(GuestEvent::EquipmentShop{binding,result});
                }
                None
            }
            HostEquipmentReply::Decision(decision)=>{
                if self.equipment_snapshot()?.equipped!=decision.equipped||decision.command_sequence<=self.equipment.consumed
                    ||decision.command_sequence>=self.next_sequence{return None;}
                self.equipment.proofs.retain(|p|p.proof.received.elapsed()<=ACTION_PROOF_AGE);
                let proof=self.equipment.proofs.iter().find(|p|p.equipped==decision.equipped&&p.proof.command==decision.command_sequence
                    &&p.proof.source==decision.source_sequence)?;
                if proof.proof.ground_changed!=decision.ground_changed(){return None;}
                self.equipment.consumed=decision.command_sequence;self.equipment.proofs.retain(|p|p.proof.command>decision.command_sequence);
                Some(GuestEvent::EquipmentAction{binding,decision})
            }
            HostEquipmentReply::ConfiguredLifecycle(event)=>self.incoming_configured_lifecycle(binding,event),
            HostEquipmentReply::ConfiguredClock(clock)=>{self.note_configured_clock(clock);None}
            _=>None,
        }
    }
    fn note_configured_clock(&mut self,clock:ConfiguredClock){
        if self.configured_equipment_opted()&&self.sequence().is_some_and(|s|s>=clock.source_sequence)
            &&self.equipment.configured_clock.is_none_or(|(old,_)|clock.source_sequence>=old.source_sequence&&clock.owner_now_s>=old.owner_now_s){
            self.equipment.configured_clock=Some((clock,Instant::now()));
        }
    }
    fn incoming_configured_lifecycle(&mut self,binding:SessionBinding,event:ConfiguredLifecycle)->Option<GuestEvent>{
        let l=event.launch;
        let catalogue=self.equipment_snapshot()?;
        if !self.configured_equipment_opted()||self.binding!=Some(binding)||catalogue.equipped!=l.equipped
            ||!event.matches_catalogue(catalogue)||l.command_sequence>=self.next_sequence||l.source_sequence>self.sequence()?{return None;}
        let source=self.sequence()?;
        match event.phase{
            ConfiguredLifecyclePhase::ActivationOnly|ConfiguredLifecyclePhase::Started{..}=>{
                if l.command_sequence<=self.equipment.consumed{return None;}
                self.equipment.proofs.retain(|p|p.proof.received.elapsed()<=ACTION_PROOF_AGE);
                let p=self.equipment.proofs.iter().find(|p|p.equipped==l.equipped&&p.proof.command==l.command_sequence&&p.proof.source==l.source_sequence)?;
                if p.proof.ground_changed{return None;}
                self.equipment.consumed=l.command_sequence;
                self.equipment.proofs.retain(|p|p.proof.command>l.command_sequence);
                if matches!(event.phase,ConfiguredLifecyclePhase::Started{..}){
                    if self.equipment.configured_flights.len()>=CONFIGURED_REPLY_PROOFS{self.equipment.configured_flights.pop_front();}
                    self.equipment.configured_flights.push_back(event);
                }
            }
            phase=>{
                let at=self.equipment.configured_flights.iter().position(|p|p.launch==l)?;
                let start=self.equipment.configured_flights[at];
                let ConfiguredLifecyclePhase::Started{due_owner_s,..}=start.phase else{return None;};
                if event.owner_now_s<start.owner_now_s||!matches!(phase,ConfiguredLifecyclePhase::Cancelled)&&event.owner_now_s<due_owner_s{return None;}
                match phase{
                    ConfiguredLifecyclePhase::Ground{source_sequence,receipt_session,receipt_command,changed,..}=>{
                        if source_sequence>source{return None;}
                        let proof=ConfiguredDueProof{source:source_sequence,session:receipt_session,command:receipt_command,changed};
                        let position=self.equipment.due_proofs.iter().position(|p|*p==proof)?;
                        self.equipment.due_proofs.remove(position);
                    }
                    ConfiguredLifecyclePhase::Object{source_sequence,object_revision,..}=>{
                        if source_sequence>source||self.object_received.is_none_or(|(_,revision)|revision!=object_revision){return None;}
                    }
                    ConfiguredLifecyclePhase::NoContact|ConfiguredLifecyclePhase::Cancelled=>{},
                    _=>return None,
                }
                self.equipment.configured_flights.remove(at);
            }
        }
        // The lifecycle only certifies its own actual source, not a later
        // unrelated locally applied frontier. Terminal miss/cancel has no new
        // ground source and relies on the separate actual Host clock status.
        let event_source=match event.phase{
            ConfiguredLifecyclePhase::Started{..}|ConfiguredLifecyclePhase::ActivationOnly=>Some(l.source_sequence),
            ConfiguredLifecyclePhase::Ground{source_sequence,..}|ConfiguredLifecyclePhase::Object{source_sequence,..}=>Some(source_sequence),
            _=>None,
        };
        if let Some(source_sequence)=event_source{self.note_configured_clock(ConfiguredClock{source_sequence,owner_now_s:event.owner_now_s});}
        Some(GuestEvent::ConfiguredLifecycle{binding,event})
    }
    pub(crate) fn action_opted(&self)->bool{self.action_opted}
    pub(crate) fn action_ready(&self)->bool{self.action_opted&&self.action_ready&&!self.recovering&&self.binding.is_some()}
    pub(crate) fn action_unsupported(&self)->bool{self.action_opted&&self.action_unsupported&&self.binding.is_some()}
    pub(crate) fn request_action_support(&mut self)->Result<(),String>{
        if !self.action_opted||self.action_ready||self.action_unsupported||self.recovering||self.replica.is_none()
            ||self.action_subscribe_at.is_some_and(|t|t.elapsed()<ACTION_SUBSCRIBE_INTERVAL){return Ok(());}
        let Some(binding)=self.binding else{return Ok(());};
        let bytes=transport::encode_action_request(binding,GuestActionRequest::Subscribe).map_err(error)?;
        // Subscribe is sent only once per bounded retry window. Unlike an
        // activation it has no command ID. Avoid closing a paid full queue.
        self.action_subscribe_at=Some(Instant::now());
        if self.link.try_send_action_subscription(1,bytes){self.action_subscribe_sent=true;}
        Ok(())
    }
    pub(crate) fn send_action(&mut self,hint:ActionHint)->Result<u64,String>{
        self.require_industry_topology_control()?;
        if !self.action_ready(){return Err("V8 guest action not negotiated".into());}
        let binding=self.binding.ok_or("V8 guest missing binding")?;
        let sequence=self.next_sequence;
        let next=sequence.checked_add(1).ok_or("Forest guest command sequence exhausted")?;
        let request=GuestActionRequest::Activate{sequence,hint};
        let bytes=transport::encode_action_request(binding,request).map_err(error)?;
        self.link.send(1,bytes)?;
        self.next_sequence=next;self.last_action=Some(request);Ok(sequence)
    }
    fn incoming_action_reply(&mut self,binding:SessionBinding,bytes:&[u8])->Option<GuestEvent>{
        if !self.action_opted||self.recovering||!self.action_subscribe_sent{return None;}
        match transport::decode_action_reply(binding,bytes).ok()?{
            HostActionReply::Ready if !self.action_unsupported=>{self.action_ready=true;None}
            HostActionReply::Unsupported if !self.action_ready=>{self.action_unsupported=true;None}
            HostActionReply::Decision(decision) if self.action_ready=>{
                if decision.command_sequence<=self.action_consumed||decision.command_sequence>=self.next_sequence{return None;}
                self.action_proofs.retain(|p|p.received.elapsed()<=ACTION_PROOF_AGE);
                let proof=self.action_proofs.iter().find(|p|p.command==decision.command_sequence&&p.source==decision.source_sequence)?;
                if proof.ground_changed!=decision.ground_changed(){return None;}
                self.action_consumed=decision.command_sequence;
                self.action_proofs.retain(|p|p.command>decision.command_sequence);
                Some(GuestEvent::ActionDecision{binding,decision})
            }
            _=>None,
        }
    }
    pub fn reconnect(&mut self, ticket: JoinTicket) -> Result<(), String> {
        if ticket.world != self.ticket.world {
            return Err("Forest reconnect must keep exact world epoch/profile; create a new guest for another world".into());
        }
        if ticket.scope()!=self.ticket.scope() {
            return Err("Forest reconnect cannot silently change network scope".into());
        }
        let link = spawn_guest_socket(ticket)?;
        self.link.stop.store(true, Ordering::Release);
        self.link = link;
        self.ticket = ticket;
        self.binding = None;self.clear_paged_guest();
        self.next_sequence = 1;
        self.last_heat = None;self.reset_action_binding();
        self.last_movement = None;
        self.next_movement = 1;
        self.movement_acked = 0;
        self.pose_requested = false;
        self.fleet_lane=None;
        self.object_requested = false;
        self.object_received = None;
        self.world_time_requested = false;
        self.world_time_current = None;
        self.story_opted=false;self.story_request_at=None;self.story_received=None;self.reset_industry_view_binding();self.industry_topology.clear();self.hd_combined_topology.clear();
        self.confirmed_pose = None;
        self.recovering = false;
        self.dead_reported = false;
        self.explicitly_disconnected = false;
        Ok(())
    }
    pub fn disconnect(&mut self) {
        self.clear_paged_guest();self.explicitly_disconnected = true;
        self.link.stop.store(true, Ordering::Release);
        self.binding = None;
        self.pose_requested = false;
        self.fleet_lane=None;
        self.object_requested = false;
        self.object_received = None;
        self.world_time_requested = false;
        self.world_time_current = None;
        self.story_opted=false;self.story_request_at=None;self.story_received=None;self.reset_industry_view_binding();self.industry_topology.clear();self.hd_combined_topology.clear();
        self.confirmed_pose = None;
        self.last_heat = None;self.reset_action_binding();
        self.recovering = false;
    }
    pub fn binding(&self) -> Option<SessionBinding> {
        self.binding
    }
    /// Genuine in-progress canonical resync, before Recovered is emitted.
    pub(crate) fn recovering(&self)->bool{self.recovering}
    pub fn surface(&self) -> Option<&FrostSurface> {
        self.replica.as_ref().map(FrostGuest::surface)
    }
    pub fn sequence(&self) -> Option<u64> {
        self.replica.as_ref().map(FrostGuest::sequence)
    }
    pub fn area_m2(&self) -> Option<f64> {
        self.replica.as_ref().map(FrostGuest::area_m2)
    }
    fn send(&self, request: &GuestRequest) -> Result<(), String> {
        if matches!(request,GuestRequest::Movement(_)|GuestRequest::Heat(_)){self.require_industry_topology_control()?;}
        let binding = self
            .binding
            .ok_or("Forest guest has not received trusted Welcome")?;
        let bytes = transport::encode_guest(binding, request).map_err(error)?;
        self.link.send(1, bytes)
    }
    /// Opt-in only after authenticated Welcome; older v1/v2 clients never
    /// receive the new pose packet, and no existing frost traffic changes.
    pub fn enable_pose_replication(&mut self) -> Result<(), String> {
        if !self.pose_requested {
            if self.fleet_pose_capability(){
                let binding=self.binding.ok_or("fleet subscriber missing trusted Welcome")?;
                let lane=self.fleet_lane.as_mut().ok_or("missing current fleet subscriber lane")?;
                let link=&self.link;
                lane.try_request_packet(binding,|bytes|link.send(1,bytes))?;
            }else{self.send(&GuestRequest::EnablePoseReplication)?;}
            self.pose_requested = true;
        }
        Ok(())
    }
    /// Explicit authenticated opt-in; legacy clients receive no v4 frames.
    pub fn enable_object_replication(&mut self) -> Result<(), String> {
        if !self.object_requested {
            self.send(&GuestRequest::EnableObjectReplication)?;
            self.object_requested = true;
        }
        Ok(())
    }
    /// Explicit opt-in; callers only enable this on worlds that negotiated
    /// the tick/status capability. A read never advances guest phase.
    pub fn enable_world_time_replication(&mut self) -> Result<(), String> {
        if !self.world_time_requested {
            self.send(&GuestRequest::EnableWorldTimeReplication)?;
            self.world_time_requested = true;
        }
        Ok(())
    }
    /// Explicit read-only coalesced request after actual Welcome and recovery.
    /// A new request is sent only on demand; no old enum/paid queue allocation.
    pub(crate) fn install_industry_topology_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()
            ||self.industry_topology.selected||self.hd_combined_topology.selected||self.compact_shape.is_none(){
            return Err("V15 requires inactive actual compact Extended Guest".into());
        }
        self.industry_topology.selected=true;Ok(())
    }
    pub(crate) fn install_hd_combined_topology_support(&mut self,world:WorldIdentity,mutation_enabled:bool)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()||self.industry_topology.selected
            ||self.hd_combined_topology.selected||self.compact_shape.is_none(){return Err("V17 requires inactive actual compact combined HD Guest".into());}
        self.hd_combined_topology.selected=true;self.hd_combined_topology.mutation_enabled=mutation_enabled;Ok(())
    }
    pub(crate) fn industry_topology_selected(&self)->bool{self.industry_topology.selected||self.hd_combined_topology.selected}
    pub(crate) fn industry_topology_control_ready(&self)->bool{
        if self.hd_combined_topology.selected{return !self.recovering&&self.replica.is_some()&&self.hd_combined_topology.ready(self.binding)
            &&self.hd_combined_dynamic_current().is_some();}
        if !self.industry_topology.selected{return true;}
        !self.recovering&&self.replica.is_some()&&self.industry_topology.ready(self.binding)
    }
    pub(crate) fn hd_combined_topology_challenge(&self)->Option<(SessionBinding,transport::HdCombinedTopologyChallenge)>{
        if self.recovering||!self.hd_combined_topology.selected{return None;}
        let row=self.hd_combined_topology.offer?;
        (self.binding==Some(row.0)&&self.sequence()? >= row.1.source
            &&self.confirmed_world_time()?.confirmed_frame>=row.1.frame).then_some(row)
    }
    pub(crate) fn take_hd_combined_topology_offer(&mut self)->Option<transport::HdCombinedTopologyOffer>{
        let row=self.hd_combined_topology_challenge()?;
        let packet=self.hd_combined_topology.packet.as_ref()?;
        if row!=(packet.binding(),packet.challenge()){self.hd_combined_topology.packet=None;return None;}
        self.hd_combined_topology.packet.take()
    }
    pub(crate) fn hd_combined_dynamic_current(&self)->Option<&transport::HdCombinedDynamicFrame>{
        let p=self.hd_combined_topology.dynamic.as_ref()?;let f=p.frontier();
        (self.hd_combined_topology_challenge()==Some((p.binding(),f.challenge))&&self.sequence()==Some(f.source)
            &&self.confirmed_world_time()==Some(p.clock())).then_some(p)
    }
    pub(crate) fn hd_combined_dynamic_acknowledged(&self)->bool{
        self.hd_combined_topology_challenge().is_some_and(|(_,c)|self.hd_combined_topology.dynamic_ack.is_some_and(|f|f.challenge==c))
    }
    pub(crate) fn ack_hd_combined_dynamic(&mut self,binding:SessionBinding,f:transport::HdCombinedDynamicFrontier)->Result<bool,String>{
        if self.hd_combined_dynamic_current().is_none_or(|p|p.binding()!=binding||p.frontier()!=f){return Err("combined dynamic ACK needs exact current applied read".into());}
        // Retry only while the initial reliable Grant is pending; a long
        // delayed ACK outside the bounded Host recent window may otherwise
        // strand admission. No per-render reliable live ACK stream.
        if self.hd_combined_topology.grant.is_some()||self.hd_combined_topology.dynamic_ack_at.is_some_and(|at|at.elapsed()<Duration::from_millis(250)){
            return Ok(false);
        }
        self.link.send(1,transport::encode_hd_combined_dynamic_guest_message(binding,transport::HdCombinedDynamicGuestMessage::Ack(f)).map_err(error)?)?;
        self.hd_combined_topology.dynamic_ack=Some(f);self.hd_combined_topology.dynamic_ack_at=Some(Instant::now());Ok(true)
    }
    pub(crate) fn hd_combined_topology_acknowledged(&self)->bool{
        self.hd_combined_topology_challenge().is_some_and(|row|self.hd_combined_topology.ack==Some(row))
    }
    pub(crate) fn ack_hd_combined_topology(&mut self,binding:SessionBinding,c:transport::HdCombinedTopologyChallenge)->Result<bool,String>{
        if self.hd_combined_topology_challenge()!=Some((binding,c))||self.hd_combined_topology.packet.is_some(){
            return Err("combined HD ACK requires exact taken current structural offer".into());}
        if self.hd_combined_topology.ack==Some((binding,c)){return Ok(false);}
        self.link.send(1,transport::encode_hd_combined_topology_guest_message(binding,transport::HdCombinedTopologyGuestMessage::Ack(c)).map_err(error)?)?;
        self.hd_combined_topology.ack=Some((binding,c));Ok(true)
    }
    pub(crate) fn hd_combined_guest_quiesce(&self)->Option<(SessionBinding,transport::HdCombinedQuiesce,bool)>{
        let row=self.hd_combined_topology.quiesce?;(self.binding==Some(row.0)&&!self.recovering).then_some(row)
    }
    pub(crate) fn ack_hd_combined_guest_quiesce(&mut self,b:SessionBinding,q:transport::HdCombinedQuiesce)->Result<bool,String>{
        let Some((current,request,ack))=self.hd_combined_guest_quiesce()else{return Err("actual selected mutation request unavailable".into());};
        if (current,request)!=(b,q)||self.industry_topology_control_ready(){return Err("foreign or live mutation ACK".into());}
        if ack{return Ok(false);}
        self.link.send(1,transport::encode_hd_combined_quiesce_ack(b,q).map_err(error)?)?;
        self.hd_combined_topology.quiesce=Some((b,q,true));Ok(true)
    }
    pub(crate) fn revoke_hd_combined_topology(&mut self)->Result<bool,String>{
        if self.hd_combined_topology.quiesce.is_some(){return Ok(false);}
        let old=self.hd_combined_topology.offer;self.hd_combined_topology.clear();
        let Some((b,c))=old.filter(|(b,_)|self.binding==Some(*b))else{return Ok(false);};
        self.link.send(1,transport::encode_hd_combined_topology_guest_message(b,transport::HdCombinedTopologyGuestMessage::Revoke(c)).map_err(error)?)?;Ok(true)
    }
    fn require_industry_topology_control(&self)->Result<(),String>{
        if !self.industry_topology_control_ready(){return Err("mandatory industry topology not granted".into());}
        Ok(())
    }
    /// The actual reliable Offer stays pending until the current authenticated
    /// monotone compact replica and real V5 clock reach its captured source.
    /// Native then validates body/terms/topology and original geometry.
    pub(crate) fn take_industry_topology_offer(&mut self)->Option<transport::IndustryTopologyOffer>{
        if !self.industry_topology.selected||self.recovering{return None;}
        let packet=self.industry_topology.packet.as_ref()?;let c=packet.challenge();
        if self.binding!=Some(packet.binding())||self.industry_topology.offer!=Some((packet.binding(),c)){
            self.industry_topology.packet=None;return None;
        }
        if self.sequence()?<c.source||self.confirmed_world_time()?.confirmed_frame<c.frame{return None;}
        self.industry_topology.packet.take()
    }
    pub(crate) fn industry_topology_challenge(&self)->Option<(SessionBinding,transport::IndustryTopologyChallenge)>{
        if self.recovering||!self.industry_topology.selected{return None;}
        let row=self.industry_topology.offer?;
        (self.binding==Some(row.0)&&self.sequence()? >= row.1.source
            &&self.confirmed_world_time()?.confirmed_frame>=row.1.frame).then_some(row)
    }
    /// Actual current matching sent ACK even before its Grant reaches us.
    /// A native presentation reset must revoke this challenge before polling
    /// a possible in-flight Grant; receipt of Offer alone remains false.
    pub(crate) fn industry_topology_acknowledged(&self)->bool{
        self.industry_topology_challenge().is_some_and(|row|self.industry_topology.ack==Some(row))
    }
    /// Caller only after actual original roots + physical collider readiness.
    /// Receipt of Offer alone never ACKs or enables input.
    pub(crate) fn ack_industry_topology(&mut self,binding:SessionBinding,c:transport::IndustryTopologyChallenge)->Result<bool,String>{
        if self.industry_topology_challenge()!=Some((binding,c))||self.industry_topology.packet.is_some(){
            return Err("industry ACK requires exact taken current structural offer".into());
        }
        if self.industry_topology.ack==Some((binding,c)){return Ok(false);}
        self.link.send(1,transport::encode_industry_topology_guest_message(binding,transport::IndustryTopologyGuestMessage::Ack(c)).map_err(error)?)?;
        self.industry_topology.ack=Some((binding,c));Ok(true)
    }
    pub(crate) fn revoke_industry_topology(&mut self)->Result<bool,String>{
        let old=self.industry_topology.offer;
        // Local controls stop BEFORE the reliable revoke is queued. A
        // delayed old Grant cannot resurrect this removed challenge.
        self.industry_topology.clear();
        let Some((binding,c))=old.filter(|(b,_)|self.binding==Some(*b))else{return Ok(false);};
        self.link.send(1,transport::encode_industry_topology_guest_message(binding,transport::IndustryTopologyGuestMessage::Revoke(c)).map_err(error)?)?;
        Ok(true)
    }
    pub(crate) fn install_industry_view_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if world!=self.ticket.world||self.binding.is_some()||self.replica.is_some()
            ||self.industry_view_supported||self.compact_shape.is_none(){
            return Err("industry view requires inactive selected compact Extended Guest".into());
        }
        self.industry_view_supported=true;Ok(())
    }
    fn reset_industry_view_binding(&mut self){
        self.industry_view_opted=false;self.industry_view_request_at=None;self.industry_view_received=None;
    }
    pub(crate) fn industry_view_binding(&self)->Option<SessionBinding>{
        (self.industry_view_supported&&!self.recovering&&self.replica.is_some()).then_some(self.binding).flatten()
    }
    pub(crate) fn request_industry_view(&mut self)->Result<bool,String>{
        let Some(binding)=self.industry_view_binding()else{return Ok(false);};
        if self.confirmed_world_time().is_none()
            ||self.industry_view_request_at.is_some_and(|t|t.elapsed()<INDUSTRY_VIEW_INTERVAL){return Ok(false);}
        let bytes=transport::encode_industry_view_request(binding).map_err(error)?;
        if !self.link.try_send_industry_view(1,bytes){return Ok(false);}
        self.industry_view_opted=true;self.industry_view_request_at=Some(Instant::now());Ok(true)
    }
    pub(crate) fn take_industry_view(&mut self)->Option<transport::IndustryViewPacket>{
        let row=self.industry_view_received.as_ref()?;
        if self.industry_view_binding()!=Some(row.binding())||self.sequence()!=Some(row.source()){
            self.industry_view_received=None;return None;
        }
        let clock=self.confirmed_world_time()?;
        // A bounded future candidate waits for the real V5 status, never
        // advances or simulates its own clock.
        if clock.confirmed_frame<row.frame(){return None;}
        if clock.confirmed_frame-row.frame()>transport::INDUSTRY_VIEW_MAX_AGE_FRAMES{
            self.industry_view_received=None;return None;
        }
        self.industry_view_received.take()
    }
    pub(crate) fn request_story_snapshot(&mut self)->Result<bool,String>{
        let Some(binding)=self.binding else{return Ok(false);};
        if self.recovering||self.replica.is_none()||self.story_request_at.is_some_and(|t|t.elapsed()<STORY_INTERVAL){return Ok(false);}
        let bytes=transport::encode_story_request(binding).map_err(error)?;
        if !self.link.try_send_story(1,bytes){return Ok(false);}
        self.story_opted=true;self.story_request_at=Some(Instant::now());Ok(true)
    }
    pub(crate) fn take_story_snapshot(&mut self)->Option<(SessionBinding,u64,Vec<u8>)>{
        let row=self.story_received.take()?;
        (!self.recovering&&self.binding==Some(row.0)&&self.sequence()==Some(row.1)).then_some(row)
    }
    pub(crate) fn story_binding(&self)->Option<SessionBinding>{
        (!self.recovering&&self.replica.is_some()).then_some(self.binding).flatten()
    }
    pub fn confirmed_world_time(&self) -> Option<WorldTimeSnapshot> {
        let binding = self.binding?;
        let (current, state) = self.world_time_current?;
        (self.world_time_requested && !self.recovering && current == binding).then_some(state)
    }
    pub fn object_replication_enabled(&self) -> bool {
        self.binding.is_some() && self.object_requested
    }
    /// Transport frontier only. Not a canonical presentation acceptance;
    /// caller applies ObjectPacket to GuestObjectReplica, and fails closed on error.
    pub fn object_received_frontier(&self) -> Option<(u64, u64)> {
        self.object_replication_enabled()
            .then_some(self.object_received)
            .flatten()
    }
    pub fn confirmed_pose(&self) -> Option<&HostPoseSnapshot> {
        self.binding?;
        self.confirmed_pose.as_ref()
    }
    /// Immutable actual host-authored read. No old binding, recovery state,
    /// second guest Fleet or standing fallback while Host drives.
    pub(crate) fn confirmed_fleet_pose(&self)->Option<&FleetPoseFrame>{
        let binding=self.binding?;
        if self.recovering||!self.pose_requested{return None;}
        self.fleet_lane.as_ref()?.confirmed(binding)
    }
    pub fn pose_replication_enabled(&self) -> bool {
        self.binding.is_some() && self.pose_requested
    }
    pub fn send_heat(&mut self, direction: DVec3) -> Result<u64, String> {
        self.require_industry_topology_control()?;
        if self.action_opted||self.equipment_opted{return Err("V8/V9 guest cannot fall back to legacy heat".into());}
        if self.recovering {
            return Err("Forest guest is recovering authoritative state".into());
        }
        let sequence = self.next_sequence;
        let next = sequence
            .checked_add(1)
            .ok_or("Forest guest command sequence exhausted")?;
        let request = GuestRequest::Heat(GuestHeatIntent {
            sequence,
            target_direction: direction.to_array(),
        });
        self.send(&request)?;
        self.next_sequence = next;
        self.last_heat = Some(request);
        Ok(sequence)
    }
    /// Retries the same immutable heat command ID. Does not advance a frontier
    /// or invent a new budget; authoritative ACK/dedupe handles lost response.
    pub fn retry_last_heat(&self) -> Result<(), String> {
        self.require_industry_topology_control()?;
        if self.equipment_opted{
            let binding=self.binding.ok_or("V9 guest missing binding")?;
            if self.equipment_snapshot().is_none(){return Err("V9 equipment not ready".into());}
            let request=self.equipment.last_action.ok_or("no V9 action to retry")?;
            return self.link.send(1,transport::encode_equipment_request_for(binding,self.equipment_mode,request).map_err(error)?);
        }
        if self.action_opted{
            let binding=self.binding.ok_or("V8 guest missing binding")?;
            if !self.action_ready(){return Err("V8 guest action not negotiated".into());}
            let request=self.last_action.ok_or("no V8 guest action to retry")?;
            return self.link.send(1,transport::encode_action_request(binding,request).map_err(error)?);
        }
        self.send(
            self.last_heat
                .as_ref()
                .ok_or("no Forest heat request in this session")?,
        )
    }
    /// One independent ordered movement lane. Backpressure never advances the
    /// next sequence or drops already-enqueued heat/recovery commands.
    pub fn send_movement(&mut self, mut intent: GuestMovementIntent) -> Result<u64, String> {
        self.require_industry_topology_control()?;
        if self.recovering {
            return Err("Forest guest is recovering authoritative state".into());
        }
        let sequence = self.next_movement;
        if sequence.saturating_sub(self.movement_acked) > MAX_MOVEMENT_IN_FLIGHT {
            return Err("Forest movement lane backpressure".into());
        }
        let next = sequence
            .checked_add(1)
            .ok_or("Forest movement sequence exhausted")?;
        intent.sequence = sequence;
        let request = GuestRequest::Movement(intent);
        self.send(&request)?;
        self.next_movement = next;
        self.last_movement = Some(request);
        Ok(sequence)
    }
    pub fn retry_last_movement(&self) -> Result<(), String> {
        self.require_industry_topology_control()?;
        self.send(
            self.last_movement
                .as_ref()
                .ok_or("no Forest movement request in this session")?,
        )
    }
    pub fn request_resume(&mut self) -> Result<(), String> {
        if self.recovering {
            return Ok(());
        }
        let after_sequence = self
            .sequence()
            .ok_or("Forest guest has no authoritative replica")?;
        self.industry_topology.clear();self.hd_combined_topology.clear();
        if self.compact_shape.is_some(){
            let binding=self.binding.ok_or("no authenticated compact guest binding")?;
            let replica=self.replica.as_ref().ok_or("no actual compact guest replica")?;
            self.link.send(1,transport::encode_compact_resume_request(binding,replica).map_err(error)?)?;
        }else{self.send(&GuestRequest::Resume { after_sequence })?;}
        self.recovering = true;self.reset_industry_view_binding();self.action_proofs.clear();self.equipment.proofs.clear();self.equipment.sent.clear();self.equipment.clear_configured();
        self.remote_breath_proofs.clear();self.remote_tools.clear_visual();
        Ok(())
    }
    fn incoming_remote_host_breath(&mut self,binding:SessionBinding,bytes:&[u8])->Option<GuestEvent>{
        if !self.remote_breath_opted||!self.remote_breath_requested||self.recovering||self.binding!=Some(binding){return None;}
        match transport::decode_remote_host_breath_reply(binding,bytes).ok()?{
            RemoteHostBreathReply::Ready if !self.remote_breath_unsupported=>{self.remote_breath_ready=true;None}
            RemoteHostBreathReply::Unsupported if !self.remote_breath_ready=>{self.remote_breath_unsupported=true;None}
            RemoteHostBreathReply::Observed(event) if self.remote_host_breath_ready()=>{
                if event.source_sequence<=self.remote_breath_consumed||event.source_sequence>self.sequence()?{return None;}
                self.remote_breath_proofs.retain(|p|p.received.elapsed()<=ACTION_PROOF_AGE);
                let proof=self.remote_breath_proofs.iter().find(|p|p.host_session==event.host_session
                    &&p.command==event.command_sequence&&p.source==event.source_sequence).copied()?;
                match event.contact{
                    ActionContact::Ground{changed,..} if changed==proof.ground_changed&&(!changed||!proof.empty)=>{},
                    ActionContact::Object{revision,..} if !proof.ground_changed&&proof.empty
                        &&self.object_received.is_some_and(|(_,r)|r==revision)=>{},
                    _=>return None,
                }
                // The exact Applied HOST_PEER tuple and separately authenticated
                // observation are both necessary. No inference from paid deltas,
                // ACK/recovery or another actor's actual receipt.
                self.remote_breath_consumed=event.source_sequence;
                self.remote_breath_proofs.retain(|p|p.source>event.source_sequence);
                Some(GuestEvent::RemoteHostBreath{binding,event})
            }
            _=>None,
        }
    }
    fn incoming_remote_host_tools(&mut self,binding:SessionBinding,bytes:&[u8])->Option<GuestEvent>{
        if !self.remote_tools.opted||!self.remote_tools.requested||self.recovering||self.binding!=Some(binding){return None;}
        match transport::decode_remote_host_tools_reply(binding,bytes).ok()?{
            RemoteHostToolsReply::Ready if !self.remote_tools.unsupported=>{self.remote_tools.ready=true;None}
            RemoteHostToolsReply::Unsupported if !self.remote_tools.ready=>{self.remote_tools.unsupported=true;None}
            RemoteHostToolsReply::Frame(mut frame) if self.remote_host_tools_ready()=>{
                let source=self.sequence()?;let revision=self.object_received.map(|(_,r)|r);
                // V13 remains independently negotiated. If V10 is selected,
                // wait for its authenticated full read catalogue, then check
                // the observed HOST slot (not the Guest's selected slot).
                if self.configured_equipment_opted(){
                    let actual=self.equipment_snapshot();
                    let mut events=[None;REMOTE_TOOLS_EVENT_SLOTS];let mut len=0;
                    for event in frame.events.into_iter().flatten(){
                        if event.matches_catalogue(actual){events[len]=Some(event);len+=1;}
                    }
                    frame.events=events;
                }
                let frame=self.remote_tools.accept(frame,source,revision)?;
                Some(GuestEvent::RemoteHostTools{binding,frame})
            },_=>None,
        }
    }
    fn guest_delta_applied(&mut self,binding:SessionBinding,delta:&ReplicaDelta)->Result<Option<GuestEvent>,String>{
        if self.remote_tools.opted&&!self.recovering&&delta.accepted.peer==HOST_PEER{
            if self.remote_tools.proofs.len()>=ACTION_PROOF_SLOTS{self.remote_tools.proofs.pop_front();}
            self.remote_tools.proofs.push_back(AppliedRemoteBreathProof{host_session:delta.accepted.session,
                command:delta.accepted.sequence,source:delta.sequence,ground_changed:delta.frost.newly_thawed_m2>0.,
                empty:delta.frost.changed_tiles.is_empty(),received:Instant::now()});
        }
        if self.remote_breath_opted&&!self.recovering&&delta.accepted.peer==HOST_PEER{
            // Receipt-only proof, not an action inferred from
            // a canonical delta. A separate exact observation
            // from the actual Host local Hauch is mandatory.
            if self.remote_breath_proofs.len()==ACTION_PROOF_SLOTS{self.remote_breath_proofs.pop_front();}
            self.remote_breath_proofs.push_back(AppliedRemoteBreathProof{host_session:delta.accepted.session,
                command:delta.accepted.sequence,source:delta.sequence,ground_changed:delta.frost.newly_thawed_m2>0.,
                empty:delta.frost.changed_tiles.is_empty(),received:Instant::now()});
        }
        if self.action_opted&&self.action_ready&&!self.recovering&&delta.accepted.peer==binding.peer
            &&delta.accepted.session==binding.session&&delta.accepted.sequence<self.next_sequence{
            if self.action_proofs.len()==ACTION_PROOF_SLOTS{self.action_proofs.pop_front();}
            self.action_proofs.push_back(AppliedActionProof{command:delta.accepted.sequence,source:delta.sequence,
                ground_changed:delta.frost.newly_thawed_m2>0.,received:Instant::now()});
        }
        if self.equipment_opted&&!self.recovering&&delta.accepted.peer==binding.peer&&delta.accepted.session==binding.session{
            if let Some(at)=self.equipment.sent.iter().position(|(command,_)|*command==delta.accepted.sequence){
                let(command,equipped)=self.equipment.sent.remove(at).expect("known sent V9 command");
                if self.equipment.proofs.len()==ACTION_PROOF_SLOTS{self.equipment.proofs.pop_front();}
                self.equipment.proofs.push_back(AppliedEquipmentProof{equipped,proof:AppliedActionProof{
                    command,source:delta.sequence,ground_changed:delta.frost.newly_thawed_m2>0.,received:Instant::now()}});
            }
        }
        if self.equipment_opted&&self.equipment_mode.configured()&&!self.recovering&&delta.accepted.peer==HOST_PEER{
            if self.equipment.due_proofs.len()>=CONFIGURED_REPLY_PROOFS{self.equipment.due_proofs.pop_front();}
            self.equipment.due_proofs.push_back(ConfiguredDueProof{source:delta.sequence,session:delta.accepted.session,
                command:delta.accepted.sequence,changed:!delta.frost.changed_tiles.is_empty()});
        }
        // The wire codec bounds this tile vector; FrostGuest
        // has just verified shape/ordering and merged it. Copy
        // only those addresses, never Mixed tile contents or
        // an inferred change of the cumulative paid area.
        Ok(Some(GuestEvent::Delta {
            sequence: self.replica.as_ref().expect("actual applied guest").sequence(),
            area_m2: self.replica.as_ref().expect("actual applied guest").area_m2(),
            changed_tiles: delta.frost.changed_tiles.iter().map(|t| t.key).collect(),
        }))
    }
    pub(crate) fn install_paged_ground_support(&mut self,world:WorldIdentity)->Result<(),String>{
        if self.paged_enabled||self.binding.is_some()||world!=self.ticket.world||self.compact_shape.is_none(){return Err("explicit inactive actual compact paged Guest required".into());}
        self.paged_enabled=true;Ok(())
    }
    pub(crate) fn paged_completed(&self)->Option<&PagedReplicaCompleted>{self.paged_completed.as_ref()}
    pub(crate) fn take_paged_aux(&mut self)->Option<Vec<u8>>{self.paged_aux.pop_front()}
    pub(crate) fn take_paged_object_delta(&mut self)->Option<Vec<u8>>{self.paged_object_deltas.pop_front()}
    pub(crate) fn take_paged_ground_delta(&mut self)->Option<(Arc<ReplicaDelta>,BeforeTiles,FrostSurface)>{self.paged_ground_deltas.pop_front()}
    pub(crate) fn send_paged_aux(&self,bytes:&[u8])->Result<bool,String>{
        let ground=self.paged_completed.as_ref().ok_or("actual paged Guest ground cut unavailable")?.seal().transfer();
        let f=PagedFrame::parse(bytes).map_err(error)?;
        if self.binding!=Some(ground.binding)||!same_cut(f.transfer,ground)||f.transfer.lane==PagedLane::Frost||f.kind!=PagedKind::Ack{return Err("foreign paged auxiliary acknowledgement".into());}
        Ok(self.link.try_send_paged_reliable(1,bytes.to_vec()))
    }
    pub(crate) fn release_paged_aux(&mut self,ground:PagedTransfer)->Result<(),String>{
        if !self.paged_enabled||!self.recovering||self.binding!=Some(ground.binding)||self.paged_completed.as_ref().is_none_or(|c|c.seal().transfer()!=ground)
            ||self.sequence()!=Some(ground.source_sequence){return Err("foreign or repeated paged Guest auxiliary release".into());}
        self.recovering=false;self.paged_recovered_event=true;self.paged_completed=None;self.paged_aux.clear();Ok(())
    }
    fn clear_paged_guest(&mut self){
        self.paged_transfer=None;self.paged_receiver=None;self.paged_completed=None;self.paged_aux.clear();self.paged_object_deltas.clear();self.paged_ground_deltas.clear();
        self.paged_initial=false;self.paged_recovered_event=false;
    }
    fn incoming_paged_ground(&mut self,bytes:&[u8])->Result<Option<GuestEvent>,String>{
        if !self.paged_enabled{return Err("unsolicited actual selected paged Guest cut".into());}
        let f=VerifiedPagedFrame::parse(bytes).map_err(error)?;let t=f.transfer;
        if t.binding.world!=self.ticket.world||t.binding.peer!=GUEST_PEER||f.kind==PagedKind::Ack{return Err("foreign paged Guest frame".into());}
        if t.lane!=PagedLane::Frost{
            let Some(ground)=self.paged_completed.as_ref().map(|c|c.seal().transfer()) else{return Ok(None);};
            if self.binding!=Some(t.binding)||!same_cut(t,ground){return Ok(None);}
            if !self.paged_aux.iter().any(|b|b==bytes){if self.paged_aux.len()>=PAGED_AUX_QUEUE{return Err("paged auxiliary data queue full".into());}self.paged_aux.push_back(bytes.to_vec());}
            return Ok(None);
        }
        if self.paged_transfer!=Some(t){
            if f.kind!=PagedKind::Manifest||f.index!=0{return Ok(None);}
            let initial=self.binding.is_none();
            if initial{if t.binding.session<=self.last_session||t.base_sequence!=0{return Err("stale or foreign selected paged welcome".into());}}
            else if self.binding!=Some(t.binding)||self.sequence()!=Some(t.base_sequence)
                ||self.paged_transfer.is_some_and(|old|t.transfer_id<=old.transfer_id){return Err("foreign current paged recovery base".into());}
            let(radius,resolution)=self.compact_shape.ok_or("actual selected paged geometry missing")?;
            self.paged_transfer=Some(t);self.paged_receiver=Some(PagedReplicaReceiver::new(t.binding,t.transfer_id,t.base_sequence,radius,resolution).map_err(error)?);
            self.paged_completed=None;self.paged_aux.clear();self.paged_object_deltas.clear();self.paged_ground_deltas.clear();self.paged_initial=initial;
            self.recovering=true;self.industry_topology.clear();self.hd_combined_topology.clear();
        }
        let receiver=self.paged_receiver.as_mut().ok_or("actual selected paged receiver missing")?;
        let ack=receiver.accept_verified(f).map_err(error)?;
        // Retry same exact page on a full ACK queue; receiver retains its proof.
        let _=self.link.try_send_paged_reliable(1,ack);
        let Some(completed)=receiver.take_completed()else{return Ok(None);};
        let surface=completed.surface().pin_compact_cut().map_err(error)?;let meta=completed.meta().clone();
        if let Some(replica)=self.replica.as_mut(){replica.resync_compact(meta,surface).map_err(replica_error)?;}
        else{self.replica=Some(FrostGuest::join_compact(meta,surface,self.ticket.world).map_err(replica_error)?);}
        self.paged_completed=Some(completed);
        if self.paged_initial{
            let event=self.finish_welcome_binding(t.binding)?;self.recovering=true;return Ok(event);
        }
        self.equipment.clear_configured();self.remote_breath_proofs.clear();self.remote_tools.clear_visual();
        Ok(None) // Actual aux seals must complete before Recovered/gameplay.
    }
    fn incoming_compact(&mut self,binding:SessionBinding,bytes:&[u8],radius:f64,resolution:u32)->Result<Option<GuestEvent>,String>{
        use transport::CompactHostFrostKind as Kind;
        let kind=transport::compact_host_frost_kind(bytes).ok_or("unexpected compact Host packet kind")?;
        match kind{
            Kind::Welcome=>Err("unexpected repeated compact welcome".into()),
            Kind::Snapshot=>{
                if self.paged_enabled{return Err("historical compact snapshot forbidden on selected paged Guest".into());}
                if !self.recovering{return Err("unsolicited compact resync snapshot".into());}
                let bootstrap=transport::decode_compact_resync_snapshot(binding,bytes,radius,resolution,
                    transport::COMPACT_WIRE_FROST_LIMITS).map_err(error)?;
                let replica=self.replica.as_mut().ok_or("no actual compact replica")?;
                bootstrap.resync_guest(replica).map_err(error)?;
                self.equipment.clear_configured();self.remote_breath_proofs.clear();self.remote_tools.clear_visual();
                self.recovering=false;
                Ok(Some(GuestEvent::Recovered{sequence:replica.sequence()}))
            }
            Kind::Delta=>{
                if self.paged_enabled{
                    if self.recovering{return Ok(None);}
                    if self.paged_ground_deltas.len()>=32{self.request_resume()?;return Ok(None);}
                    let result=transport::accept_compact_confirmed_delta_with_before(binding,self.replica.as_mut().ok_or("no actual paged replica")?,bytes);
                    return match result{
                        Ok(Some((delta,before)))=>{let after=self.replica.as_ref().ok_or("actual paged replica missing")?.surface().pin_compact_cut().map_err(error)?;
                            let event=self.guest_delta_applied(binding,&delta)?;self.paged_ground_deltas.push_back((delta,before,after));Ok(event)},
                        Ok(None)=>Ok(None),Err(transport::WireError::Replica(ReplicaError::DeltaGap{..}))=>{self.request_resume()?;Ok(None)},Err(e)=>Err(error(e)),
                    };
                }
                let result=transport::accept_compact_confirmed_delta(binding,
                    self.replica.as_mut().ok_or("no actual compact replica")?,bytes);
                match result{
                    Ok(Some(delta))=>self.guest_delta_applied(binding,&delta),
                    Ok(None)=>Ok(None), // authenticated duplicate, no application or proof
                    Err(transport::WireError::Replica(ReplicaError::DeltaGap{..}))=>{self.request_resume()?;Ok(None)}
                    Err(e)=>Err(error(e)),
                }
            }
        }
    }
    fn finish_welcome_binding(&mut self,binding:SessionBinding)->Result<Option<GuestEvent>,String>{
        self.fleet_lane=self.fleet_limits.clone().map(|limits|GuestFleetLane::new(binding,limits)).transpose()?;
        self.binding = Some(binding);
        self.industry_topology.last_serial=0;self.hd_combined_topology.last_serial=0;self.hd_combined_topology.last_mutation=0;
        self.last_session = binding.session;
        self.next_sequence = 1;
        self.last_heat = None;self.reset_action_binding();
        self.last_movement = None;
        self.next_movement = 1;
        self.movement_acked = 0;
        self.pose_requested = false;
        self.object_requested = false;
        self.object_received = None;
        self.world_time_requested = false;
        self.world_time_current = None;
        self.story_opted=false;self.story_request_at=None;self.story_received=None;self.reset_industry_view_binding();self.industry_topology.clear();self.hd_combined_topology.clear();
        self.confirmed_pose = None;
        self.recovering = false;
        Ok(Some(GuestEvent::Ready(binding)))
    }
    fn incoming(&mut self, bytes: &[u8]) -> Result<Option<GuestEvent>, String> {
        if paging::is_paged_frame(bytes){return self.incoming_paged_ground(bytes);}
        if bytes.starts_with(b"FRPODL01"){
            let b=self.binding.ok_or("paged object delta before actual selected binding")?;
            if !self.paged_enabled||!paged_object_delta_binding(bytes,b){return Err("foreign selected paged object delta".into());}
            if self.recovering{return Ok(None);}
            if self.paged_object_deltas.len()>=32{self.request_resume()?;return Ok(None);}
            self.paged_object_deltas.push_back(bytes.to_vec());return Ok(None);
        }
        let Some(binding) = self.binding else {
            if transport::is_industry_topology_frame(bytes)||transport::is_hd_combined_topology_frame(bytes)||transport::is_hd_combined_dynamic_frame(bytes)||transport::is_hd_combined_quiesce_frame(bytes){return Err("mandatory industry topology before actual Welcome".into());}
            if transport::is_any_story_host_frame(bytes)||transport::is_story_request(bytes)||transport::is_action_frame(bytes)||transport::is_equipment_frame(bytes)
                ||transport::is_remote_host_breath_frame(bytes)||transport::is_remote_host_tools_frame(bytes)||transport::is_industry_view_frame(bytes){return Ok(None);}
            if self.paged_enabled{return Err("historical bootstrap forbidden on selected paged Guest".into());}
            let binding=if let Some((radius,resolution))=self.compact_shape{
                let bootstrap=transport::decode_compact_welcome(self.ticket.world,GUEST_PEER,
                    self.last_session,bytes,radius,resolution,transport::COMPACT_WIRE_FROST_LIMITS).map_err(error)?;
                let binding=bootstrap.binding();
                if let Some(replica)=self.replica.as_mut(){bootstrap.resync_guest(replica).map_err(error)?;}
                else{self.replica=Some(bootstrap.into_guest().map_err(error)?);}
                binding
            }else{
                let (binding, snapshot) = transport::decode_welcome(self.ticket.world, bytes).map_err(error)?;
                if binding.peer != GUEST_PEER || binding.session <= self.last_session {
                    return Err("Forest welcome assigned stale/unexpected session".into());
                }
                if let Some(replica) = self.replica.as_mut() {
                    replica.resync(snapshot).map_err(replica_error)?;
                } else {
                    self.replica = Some(FrostGuest::join(snapshot).map_err(replica_error)?);
                }
                binding
            };
            return self.finish_welcome_binding(binding);
        };
        if transport::is_compact_frost_frame(bytes){
            let(radius,resolution)=self.compact_shape.ok_or("unsolicited compact paid lane on historical Guest")?;
            return self.incoming_compact(binding,bytes,radius,resolution);
        }
        if transport::is_remote_host_breath_frame(bytes){return Ok(self.incoming_remote_host_breath(binding,bytes));}
        if transport::is_remote_host_tools_frame(bytes){return Ok(self.incoming_remote_host_tools(binding,bytes));}
        if transport::is_action_frame(bytes){return Ok(self.incoming_action_reply(binding,bytes));}
        if transport::is_equipment_frame(bytes){return Ok(self.incoming_equipment_reply(binding,bytes));}
        if transport::is_hd_combined_quiesce_frame(bytes){
            if !self.hd_combined_topology.mutation_enabled{return Err("unsolicited V23 paid-topology request".into());}
            let q=transport::decode_hd_combined_quiesce_request(binding,bytes).map_err(error)?;
            if !self.recovering&&self.hd_combined_topology.accept_quiesce(binding,q){
                // Retire stale retry gestures, preserving authenticated sequence
                // and pending receipt/order reconciliation.
                self.last_heat=None;self.last_action=None;self.last_movement=None;self.equipment.last_action=None;
            }
            return Ok(None);
        }
        if transport::is_hd_combined_dynamic_frame(bytes){
            if !self.hd_combined_topology.selected{return Err("unsolicited combined HD dynamic observation".into());}
            let message=transport::decode_hd_combined_dynamic_host_message(binding,bytes).map_err(error)?;
            if self.recovering{return Ok(None);}
            match message{
                transport::HdCombinedDynamicHostMessage::Frame(p)=>self.hd_combined_topology.accept_dynamic(p)?,
                transport::HdCombinedDynamicHostMessage::Revoke(f)=>{
                    if self.hd_combined_topology.offer==Some((binding,f.challenge)){
                        self.hd_combined_topology.clear();
                    }
                }
            }return Ok(None);
        }
        if transport::is_hd_combined_topology_frame(bytes){
            if !self.hd_combined_topology.selected{return Err("unsolicited combined HD topology offer".into());}
            let message=transport::decode_hd_combined_topology_host_message(binding,bytes).map_err(error)?;
            if self.recovering{return Ok(None);}
            match message{
                transport::HdCombinedTopologyHostMessage::Offer(p)=>self.hd_combined_topology.accept_offer(p),
                transport::HdCombinedTopologyHostMessage::Revoke(c)=>{
                    if self.hd_combined_topology.offer==Some((binding,c)){self.hd_combined_topology.clear();}
                }
                // Exact authenticated prior native ACK only. A raw or stale
                // Grant does not resurrect a revoked presentation.
                transport::HdCombinedTopologyHostMessage::Grant(c)=>self.hd_combined_topology.accept_grant(binding,c),
            }return Ok(None);
        }
        if transport::is_industry_topology_frame(bytes){
            if !self.industry_topology.selected{return Err("unsolicited mandatory industry topology offer".into());}
            let message=transport::decode_industry_topology_host_message(binding,bytes).map_err(error)?;
            if self.recovering{return Ok(None);}
            match message{
                transport::IndustryTopologyHostMessage::Offer(packet)=>self.industry_topology.accept_offer(packet),
                transport::IndustryTopologyHostMessage::Grant(c)=>self.industry_topology.accept_grant(binding,c),
                transport::IndustryTopologyHostMessage::Revoke(c)=>{
                    if self.industry_topology.offer==Some((binding,c)){self.industry_topology.clear();self.hd_combined_topology.clear();}
                }
            }return Ok(None);
        }
        if transport::is_industry_view_frame(bytes){
            if self.industry_view_opted&&self.industry_view_binding()==Some(binding){
                if let Ok((source,frame))=transport::industry_view_payload_frontier(binding,bytes){
                    if self.sequence()==Some(source)&&self.confirmed_world_time().is_some_and(|clock|
                        clock.confirmed_frame.abs_diff(frame)<=transport::INDUSTRY_VIEW_MAX_AGE_FRAMES)
                        &&self.industry_view_received.as_ref().is_none_or(|old|frame>=old.frame()){
                        self.industry_view_received=transport::decode_industry_view_payload(binding,bytes).ok();
                    }
                }
            }
            return Ok(None);
        }
        if transport::is_story_request(bytes){return Ok(None);}
        if transport::is_any_story_host_frame(bytes){
            // Superseded, malformed, unsolicited or future optional story is
            // dropped before any clone/checksum/decode. Paid FrostGuest is
            // unaffected; only one exact-current story candidate retained.
            if self.story_opted&&!self.recovering{
                let selected=if self.compact_shape.is_some(){transport::compact_story_host_frontier(binding,bytes)}
                    else{transport::story_host_frontier(binding,bytes)};
                if let Ok(sequence)=selected{
                    if self.sequence()==Some(sequence){self.story_received=Some((binding,sequence,bytes.to_vec()));}
                }
            }
            return Ok(None);
        }
        if transport::is_fleet_frame(bytes){
            let lane=self.fleet_lane.as_mut().ok_or("unsolicited fleet host pose without selected capability")?;
            lane.accept_pose_packet(binding,bytes,self.next_movement.checked_sub(1).ok_or("invalid guest movement frontier")?)?;
            let pose=lane.confirmed(binding).ok_or("accepted fleet pose missing current binding")?;
            return Ok(Some(GuestEvent::PoseConfirmed{sequence:pose.sequence,host_tick:pose.host_tick}));
        }
        if transport::is_object_frame(bytes) {
            if !self.object_requested {
                return Err("unsolicited object replication packet".into());
            }
            let packet = transport::decode_object_host(binding, bytes).map_err(error)?;
            match (&packet, self.object_received) {
                (ObjectHostPacket::Snapshot { sequence: 0, .. }, None) => {}
                (ObjectHostPacket::Delta { sequence, delta }, Some((old, revision)))
                    if old.checked_add(1) == Some(*sequence) && delta.base_revision == revision => {
                }
                _ => {
                    return Err("stale/discontinuous guest object lane or repeated snapshot".into());
                }
            }
            self.object_received = Some((packet.sequence(), packet.revision()));
            return Ok(Some(GuestEvent::ObjectPacket { binding, packet }));
        }
        if self.compact_shape.is_some()&&!transport::is_compact_legacy_host_control(bytes){
            return Err("legacy paid/replay packet refused by selected compact Guest".into());
        }
        match transport::decode_host(binding, bytes).map_err(error)? {
            HostPacket::Welcome(_) => Err("unexpected repeated Forest welcome".into()),
            HostPacket::Snapshot(snapshot) => {
                let replica = self.replica.as_mut().unwrap();
                replica.resync(snapshot).map_err(replica_error)?;
                self.equipment.clear_configured();self.remote_breath_proofs.clear();self.remote_tools.clear_visual();
                Ok(Some(GuestEvent::Recovered {
                    sequence: replica.sequence(),
                }))
            }
            HostPacket::Delta(delta) => {
                let replica = self.replica.as_mut().unwrap();
                match replica.apply(&delta) {
                    Ok(GuestResult::Applied) => {
                        self.guest_delta_applied(binding,&delta)
                    },
                    Ok(GuestResult::Duplicate) => Ok(Some(GuestEvent::Duplicate {
                        sequence: delta.sequence,
                    })),
                    Err(ReplicaError::DeltaGap { .. }) => {
                        self.request_resume()?;
                        Ok(None)
                    }
                    Err(e) => Err(replica_error(e)),
                }
            }
            HostPacket::Ack {
                accepted_through, ..
            } => {
                if accepted_through >= self.next_sequence {
                    return Err(
                        "Forest acknowledgement exceeds locally sent command sequence".into(),
                    );
                }
                if self.equipment_opted{self.equipment.sent.retain(|(command,_)|*command>accepted_through);}
                Ok(Some(GuestEvent::Acknowledged { accepted_through }))
            }
            HostPacket::WorldTimeSnapshot(state) => {
                if !self.world_time_requested { return Err("unsolicited world-time status".into()); }
                state.validate(binding.world.profile).map_err(str::to_string)?;
                if let Some(old) = self.world_time_frontier {
                    old.validate_successor(state).map_err(str::to_string)?;
                }
                self.world_time_frontier = Some(state);
                self.world_time_current = Some((binding,state));
                Ok(None)
            }
            HostPacket::PoseSnapshot(p) => {
                if self.fleet_pose_capability(){return Err("unexpected standing v3 pose on v6 fleet world".into());}
                if !self.pose_requested || p.guest_accepted_through >= self.next_movement {
                    return Err("unsolicited/future guest pose packet".into());
                }
                if let Some(old) = self.confirmed_pose {
                    if old.sequence.checked_add(1) != Some(p.sequence)
                        || p.host_tick <= old.host_tick
                        || p.guest_accepted_through < old.guest_accepted_through
                        || p.guest_simulated_through < old.guest_simulated_through
                    {
                        return Err("stale or discontinuous host pose lane".into());
                    }
                } else if p.sequence != 1 {
                    return Err("host pose lane must start at sequence 1".into());
                }
                self.confirmed_pose = Some(p);
                Ok(Some(GuestEvent::PoseConfirmed {
                    sequence: p.sequence,
                    host_tick: p.host_tick,
                }))
            }
            HostPacket::MovementAck { accepted_through } => {
                if accepted_through >= self.next_movement || accepted_through < self.movement_acked
                {
                    return Err("invalid Forest movement ACK frontier".into());
                }
                self.movement_acked = accepted_through;
                Ok(Some(GuestEvent::MovementAcknowledged { accepted_through }))
            }
            HostPacket::ReplayComplete { host_sequence } => {
                self.recovering = false;
                let seq = self.sequence().unwrap();
                if seq < host_sequence {
                    self.request_resume()?;
                    Ok(None)
                } else {
                    Ok(Some(GuestEvent::Recovered { sequence: seq }))
                }
            }
        }
    }
    /// Nonblocking bounded network poll, no guest-side heat/money authority.
    pub fn poll(&mut self) -> Vec<GuestEvent> {
        // Explicit disconnect/rejoin never decodes queued frames from the old session.
        if self.explicitly_disconnected||self.dead_reported&&self.binding.is_none() {
            return Vec::new();
        }
        let mut events = Vec::new();
        if std::mem::take(&mut self.paged_recovered_event){if let Some(sequence)=self.sequence(){events.push(GuestEvent::Recovered{sequence});}}
        let mut bytes = 0;
        let mut drained = false;
        for _ in 0..MAX_POLL_EVENTS {
            let Some(event) = self.link.event() else {
                drained = true;
                break;
            };
            match event {
                NetEvent::Connected(_) => {} // no authority until authenticated Welcome parsed
                NetEvent::Packet(_, frame) => {
                    bytes += frame.size;
                    match self.incoming(&frame.bytes) {
                        Ok(Some(e)) => events.push(e),
                        Ok(None) => {}
                        Err(e) => {
                            self.disconnect();
                            events.push(GuestEvent::Error(e));
                            break;
                        }
                    }
                }
                NetEvent::Closed(_, reason) => {
                    self.dead_reported = true;
                    self.binding = None;self.clear_paged_guest();
                    self.recovering = false;
                    self.last_heat = None;self.reset_action_binding();
                    events.push(GuestEvent::Disconnected(reason));
                    break; // all remaining optional frames belong to this retired socket
                }
                NetEvent::Fault(reason) => {
                    self.dead_reported = true;
                    self.binding = None;self.clear_paged_guest();
                    self.recovering = false;
                    events.push(GuestEvent::Error(reason));
                    break;
                }
            }
            if bytes >= MAX_POLL_BYTES {
                break;
            }
        }
        if drained && !self.link.alive() && !self.dead_reported {
            self.dead_reported = true;
            self.binding = None;self.clear_paged_guest();
            self.recovering = false;
            events.push(GuestEvent::Disconnected(
                "Forest local guest worker stopped".into(),
            ));
        }
        if self.binding.is_none() {
            self.fleet_lane=None;
            self.confirmed_pose=None;
            self.pose_requested=false;
            self.object_requested = false;
            self.object_received = None;
            self.world_time_requested = false;
            self.world_time_current = None;
            self.story_opted=false;self.story_request_at=None;self.story_received=None;self.reset_industry_view_binding();self.industry_topology.clear();self.hd_combined_topology.clear();
            self.reset_action_binding();
            events.retain(|e| !matches!(e, GuestEvent::ObjectPacket { .. }|GuestEvent::ActionDecision{..}|GuestEvent::EquipmentShop{..}|GuestEvent::EquipmentAction{..}|GuestEvent::ConfiguredLifecycle{..}|GuestEvent::RemoteHostBreath{..}|GuestEvent::RemoteHostTools{..}));
        }
        if self.recovering||events.iter().any(|e|matches!(e,GuestEvent::Recovered{..})){
            self.reset_industry_view_binding();
            self.equipment.clear_configured();self.remote_breath_proofs.clear();self.remote_tools.clear_visual();
            events.retain(|e| !matches!(e,GuestEvent::ActionDecision{..}|GuestEvent::EquipmentAction{..}|GuestEvent::ConfiguredLifecycle{..}|GuestEvent::RemoteHostBreath{..}|GuestEvent::RemoteHostTools{..}));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn actual_unowned_plasmaball_catalogue_admits_v10_before_first_tool_purchase(){
        use super::*;
        let assets=std::env::var_os("FOREST_ASSET_ROOT").map(std::path::PathBuf::from)
            .unwrap_or_else(||std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let economy=ForestEconomy::load_for_extended(&assets,true).unwrap();
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},GUEST_PEER,2).unwrap();
        let v10=EquipmentWireMode::ConfiguredV10;
        let v9=EquipmentWireMode::DirectV9;
        let lane=HostEquipmentState::new(b,v10);
        let snap=lane.snapshot(&economy,0).unwrap();
        assert_eq!(snap.offers.iter().flatten().count(),EQUIPMENT_COUNT);
        assert!(!snap.owned(13));assert_eq!(snap.offer(13).unwrap().reach_m,100.);
        let bytes=transport::encode_equipment_reply_for(b,v10,HostEquipmentReply::Snapshot(snap)).unwrap();
        assert_eq!(transport::decode_equipment_reply_for(b,v10,&bytes).unwrap(),HostEquipmentReply::Snapshot(snap));
        assert!(transport::decode_equipment_reply_for(b,v9,&bytes).is_err());
        let old=HostEquipmentState::new(b,v9).snapshot(&economy,0).unwrap();
        assert_eq!(old.offers.iter().flatten().count(),DIRECT_COUNT);
        assert!(old.validate_for(v9).is_ok());assert!(old.offer(13).is_none());
        let mut too_far=snap;too_far.offers[13].as_mut().unwrap().reach_m=100.001;
        assert!(too_far.validate_for(v10).is_err());
        let mut foreign=snap;foreign.offers[10].as_mut().unwrap().reach_m=100.;
        assert!(foreign.validate_for(v10).is_err());
        let mut direct=snap;direct.offers[0].as_mut().unwrap().reach_m=60.001;
        assert!(direct.validate_for(v10).is_err());
        let launch=transport::ConfiguredLaunchId{equipped:GuestEquipment{index:13,generation:2},
            command_sequence:1,source_sequence:1,serial:1,mount_generation:1};
        let started=ConfiguredLifecycle{launch,owner_now_s:1.,phase:ConfiguredLifecyclePhase::Started{
            origin_body:[2001.7,0.,0.],end_body:[2001.7,100.,0.],due_owner_s:4.}};
        assert!(started.validate().is_ok());assert!(started.matches_catalogue(&snap));
        let narrower=EquipmentSnapshot{offers:{let mut a=snap.offers;a[13].as_mut().unwrap().reach_m=80.;a},..snap};
        assert!(!started.matches_catalogue(&narrower));
    }
    #[test]
    fn selected_paid_topology_quiesce_retires_exact_lease_and_rejects_replayed_ack(){
        use super::*;
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},GUEST_PEER,2).unwrap();
        let foreign=SessionBinding::new(b.world,GUEST_PEER,3).unwrap();
        let c=transport::HdCombinedTopologyChallenge{serial:1,source:8,frame:13,industry_revision:1,static_stamp:9};
        let f=transport::HdCombinedDynamicFrontier{challenge:c,source:8,frame:13,stamp:19};
        let q=transport::HdCombinedQuiesce{challenge:c,serial:1};
        let mut guest=GuestHdCombinedTopology{selected:true,last_serial:c.serial,offer:Some((b,c)),ack:Some((b,c)),grant:Some((b,c)),dynamic_ack:Some(f),..Default::default()};
        assert!(guest.ready(Some(b)));assert!(!guest.accept_quiesce(b,q)); // historical V17/V19 cannot opt in from traffic
        guest.mutation_enabled=true;
        assert!(!guest.accept_quiesce(foreign,q));assert!(guest.accept_quiesce(b,q));
        assert!(!guest.ready(Some(b)));assert!(!guest.accept_quiesce(b,q));
        assert_eq!(guest.quiesce,Some((b,q,false)));guest.accept_grant(b,c);assert!(!guest.ready(Some(b)));
        let mut host=HostHdCombinedTopology{selected:true,mutation_enabled:true,last_serial:c.serial,last_mutation:q.serial,quiesce:Some((b,q,false)),..Default::default()};
        assert!(host.retired_mutation_controls(b));host.accept_quiesce_ack(foreign,q);
        host.accept_quiesce_ack(b,transport::HdCombinedQuiesce{serial:2,..q});assert_eq!(host.quiesce,Some((b,q,false)));
        host.accept_quiesce_ack(b,q);assert_eq!(host.quiesce,Some((b,q,true)));assert!(!host.ready(b));
        host.clear();host.accept_quiesce_ack(b,q);host.accept_ack(b,c);assert!(host.quiesce.is_none());assert!(!host.ready(b));
        assert!(host.retired_mutation_controls(b)); // only a new actual offer + Grant can release input
    }
    #[test]
    fn selected_paged_aux_identity_must_share_cut_not_just_planet(){
        use super::*;
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},GUEST_PEER,2).unwrap();
        let ground=PagedTransfer::new(b,5,8,12,PagedLane::Frost).unwrap();
        assert!(same_cut(ground,PagedTransfer{lane:PagedLane::Object,..ground}));
        assert!(same_cut(ground,PagedTransfer{lane:PagedLane::Story,..ground}));
        assert!(!same_cut(ground,PagedTransfer{transfer_id:6,lane:PagedLane::Story,..ground}));
        assert!(!same_cut(ground,PagedTransfer{source_sequence:13,lane:PagedLane::Object,..ground}));
        assert!(!same_cut(ground,PagedTransfer{base_sequence:9,..ground}));
        assert!(!same_cut(ground,PagedTransfer{binding:SessionBinding::new(b.world,GUEST_PEER,3).unwrap(),..ground}));
    }
    #[test]
    fn remote_host_tools_requires_applied_once_current_selection(){
        use super::*;
        let mut state=GuestRemoteTools::default();
        let eq=RemoteHostToolEquipment{index:1,generation:1};
        let stamp=RemoteHostToolStamp{host_session:9,generation:1,index:Some(1),source_sequence:7,confirmed_frame:4,configured_owner_bits:None};
        let ray=ActionRay{eye_body:[2001.7,0.,0.],forward_body:[0.,0.,1.]};
        let contact=ActionContact::Ground{point_body:[2001.7,0.,1.],normal_body:[1.,0.,0.],changed:true};
        let event=RemoteHostToolEvent::Direct{equipment:eq,command_sequence:5,source_sequence:7,ray,contact};
        let frame=RemoteHostToolsFrame{stamp,events:[Some(event),None,None,None]};
        assert!(state.accept(frame,6,None).is_none());
        assert_eq!(state.accept(frame,7,None).unwrap().events,[None;REMOTE_TOOLS_EVENT_SLOTS]);
        let proof=|command,source,positive|AppliedRemoteBreathProof{host_session:9,command,source,ground_changed:positive,empty:!positive,received:Instant::now()};
        state.proofs.push_back(proof(5,7,true));
        assert_eq!(state.accept(frame,7,None).unwrap().events,[None;REMOTE_TOOLS_EVENT_SLOTS]); // no replay on equal frame
        let live=RemoteHostToolsFrame{stamp:RemoteHostToolStamp{confirmed_frame:5,source_sequence:8,..stamp},
            events:[Some(RemoteHostToolEvent::Direct{equipment:eq,command_sequence:6,source_sequence:8,ray,contact}),None,None,None]};
        state.proofs.push_back(proof(6,8,true));
        assert_eq!(state.accept(live,8,None).unwrap().events,live.events);
        assert!(state.proof(9,6,8).is_none());
        assert_eq!(state.accept(live,8,None).unwrap().events,[None;REMOTE_TOOLS_EVENT_SLOTS]);
        let high=RemoteHostToolEquipment{index:10,generation:2};
        let launch=RemoteHostConfiguredLaunch{command_sequence:7,source_sequence:9,serial:3,mount_generation:2};
        let high_stamp=RemoteHostToolStamp{index:Some(10),generation:2,source_sequence:9,confirmed_frame:6,configured_owner_bits:Some(1.0f64.to_bits()),..stamp};
        let start=RemoteHostToolEvent::Configured{equipment:high,launch,owner_now_s:1.,phase:ConfiguredLifecyclePhase::Started{
            origin_body:[2001.7,0.,0.],end_body:[2001.7,0.,1.],due_owner_s:2.}};
        state.proofs.push_back(proof(7,9,false));
        let start_frame=RemoteHostToolsFrame{stamp:high_stamp,events:[Some(start),None,None,None]};
        assert_eq!(state.accept(start_frame,9,None).unwrap().events,start_frame.events);
        let due=RemoteHostToolEvent::Configured{equipment:high,launch,owner_now_s:2.,phase:ConfiguredLifecyclePhase::Ground{
            source_sequence:10,receipt_session:9,receipt_command:8,point_body:[2001.7,0.,1.],normal_body:Some([1.,0.,0.]),changed:true}};
        let due_frame=RemoteHostToolsFrame{stamp:RemoteHostToolStamp{source_sequence:10,confirmed_frame:7,configured_owner_bits:Some(2.0f64.to_bits()),..high_stamp},events:[Some(due),None,None,None]};
        state.proofs.push_back(proof(8,10,true));
        assert_eq!(state.accept(due_frame,10,None).unwrap().events,due_frame.events);
        assert!(state.proof(9,8,10).is_none());
        let replay=RemoteHostToolsFrame{stamp:RemoteHostToolStamp{confirmed_frame:8,..due_frame.stamp},..due_frame};
        assert_eq!(state.accept(replay,10,None).unwrap().events,[None;REMOTE_TOOLS_EVENT_SLOTS]);
        assert!(state.accept(live,10,None).is_none());
        // Same binding, direct interlude does not reset the existing owner
        // clock. A later configured stamp cannot roll it back.
        let idle=RemoteHostToolsFrame{stamp:RemoteHostToolStamp{index:Some(1),generation:3,confirmed_frame:9,
            configured_owner_bits:None,..replay.stamp},events:[None;REMOTE_TOOLS_EVENT_SLOTS]};
        assert!(state.accept(idle,10,None).is_some());
        let rollback=RemoteHostToolsFrame{stamp:RemoteHostToolStamp{index:Some(11),generation:4,confirmed_frame:10,
            configured_owner_bits:Some(1.5f64.to_bits()),..idle.stamp},events:[None;REMOTE_TOOLS_EVENT_SLOTS]};
        assert!(state.accept(rollback,10,None).is_none());
        state.clear_visual();assert!(state.current.is_none()&&state.flights.is_empty());
        assert!(state.accept(rollback,10,None).is_none());
    }
    #[test]
    fn remote_direct_observation_requires_same_actual_accepted_tuple(){
        use super::*;
        let world=WorldIdentity{epoch:1,profile:7};
        let binding=SessionBinding::new(world,GUEST_PEER,19).unwrap();
        let action_for=|index:usize|HostAction{
            delta:Some(Arc::new(ReplicaDelta{version:crate::replica::REPLICA_VERSION,world,sequence:9,
                accepted:CommandId{peer:GUEST_PEER,session:19,sequence:3},authoritative_area_m2:0.,
                frost:crate::thaw::ThawDelta{version:crate::thaw::FINE_FROST_VERSION,radius_m:2000.,
                    face_resolution:crate::thaw::FINE_FACE_RESOLUTION,newly_thawed_m2:0.,changed_cells:0,changed_tiles:Vec::new()}})),
            credited_m2:0.,paid_after_m2:0.,credited_euros:0.,initiating_peer:GUEST_PEER,tool_index:Some(index),
            accepted_object:false,accepted_configured:false,object_changed:false,denial:None,send_failure:None,
            remote_accepted_breath:None,remote_accepted_direct:None,
        };
        let decision_for=|index:u8|EquipmentActionDecision{command_sequence:3,source_sequence:9,
            equipped:GuestEquipment{index,generation:2},outcome:EquipmentActionOutcome::Accepted{
                ray:ActionRay{eye_body:[2001.7,0.,0.],forward_body:[0.,0.,1.]},
                contact:ActionContact::NoContact(transport::DirectNoContact::Miss)}};
        // Presentation validator fixture only, no real command or payment.
        for mode in [EquipmentWireMode::DirectV9,EquipmentWireMode::ConfiguredV10]{
            for i in 0..DIRECT_COUNT{
                let mut a=action_for(i);let d=decision_for(i as u8);
                a.remember_remote_accepted_direct(binding,mode,d);
                let r=a.remote_accepted_direct().unwrap();assert_eq!((r.binding,r.decision),(binding,d));
                let mut wrong=action_for(i);let mut stale=d;stale.source_sequence+=1;
                wrong.remember_remote_accepted_direct(binding,mode,stale);
                assert!(wrong.remote_accepted_direct().is_none());
                let mut failed=action_for(i);failed.send_failure=Some("fixture".into());
                failed.remember_remote_accepted_direct(binding,mode,d);assert!(failed.remote_accepted_direct().is_none());
                let mut denied=action_for(i);denied.denial=Some(HeatDenial::NoTrustedContact);
                denied.remember_remote_accepted_direct(binding,mode,d);assert!(denied.remote_accepted_direct().is_none());
                let mut other=action_for(i);
                other.remember_remote_accepted_direct(SessionBinding::new(world,GUEST_PEER,20).unwrap(),mode,d);
                assert!(other.remote_accepted_direct().is_none());
            }
        }
        let mut high=action_for(DIRECT_COUNT);
        high.remember_remote_accepted_direct(binding,EquipmentWireMode::ConfiguredV10,decision_for(DIRECT_COUNT as u8));
        assert!(high.remote_accepted_direct().is_none());
        let mut paid=action_for(1);paid.credited_m2=0.01;
        paid.remember_remote_accepted_direct(binding,EquipmentWireMode::DirectV9,decision_for(1));
        assert!(paid.remote_accepted_direct().is_none());
    }
    #[test]
    fn mandatory_industry_topology_needs_exact_offer_ack_grant_and_new_serial_after_reset(){
        use super::*;
        let b=SessionBinding::new(WorldIdentity{epoch:3,profile:7},GUEST_PEER,1).unwrap();
        let other=SessionBinding::new(b.world,GUEST_PEER,2).unwrap();
        let mut host=HostIndustryTopology::default();
        let mut guest=GuestIndustryTopology::default();
        assert!(host.ready(b)&&guest.ready(Some(b))); // historical default
        host.selected=true;guest.selected=true;
        assert!(!host.ready(b)&&!guest.ready(Some(b)));
        let c=transport::IndustryTopologyChallenge{serial:1,source:8,frame:13,revision:0,stamp:97};
        let mut raw=vec![0;80];raw[..8].copy_from_slice(b"FRINDVW1");raw[8..10].copy_from_slice(&1u16.to_le_bytes());
        raw[12..20].copy_from_slice(&3u64.to_le_bytes());raw[20..28].copy_from_slice(&7u64.to_le_bytes());
        raw[36..44].copy_from_slice(&8u64.to_le_bytes());raw[44..52].copy_from_slice(&13u64.to_le_bytes());
        let make=|c|match transport::decode_industry_topology_host_message(b,
            &transport::encode_industry_topology_offer(b,c,raw.clone()).unwrap()).unwrap(){
            transport::IndustryTopologyHostMessage::Offer(o)=>o,_=>unreachable!()};
        host.offer=Some((b,c));guest.accept_offer(make(c));
        guest.accept_grant(b,c);host.accept_ack(other,c);
        assert!(host.ack.is_none()&&!host.ready(b)&&!guest.ready(Some(b)));
        // These are pure state-machine fixtures, not a native readiness
        // witness: production sends ACK/grant only after actual proof.
        guest.packet.take();guest.ack=Some((b,c));host.accept_ack(b,c);
        assert!(!host.ready(b)&&!guest.ready(Some(b)));
        host.grant=Some((b,c));guest.accept_grant(b,c);
        assert!(host.ready(b)&&guest.ready(Some(b))&&!guest.ready(Some(other)));
        host.clear();guest.clear();guest.accept_grant(b,c);host.accept_ack(b,c);
        guest.accept_offer(make(c));
        assert!(guest.offer.is_none()&&host.ack.is_none()&&!host.ready(b)&&!guest.ready(Some(b)));
        let next=transport::IndustryTopologyChallenge{serial:2,..c};
        guest.accept_offer(make(next));host.offer=Some((b,next));host.accept_ack(b,c);
        assert_eq!(guest.offer,Some((b,next)));assert!(host.ack.is_none());
        assert!(!host.ready(b)&&!guest.ready(Some(b)));
    }
    #[test]
    fn industry_view_has_independent_single_optional_queue(){
        let(link,worker)=super::link_pair();
        worker.event(super::NetEvent::Connected(1)).unwrap();
        assert!(matches!(link.event(),Some(super::NetEvent::Connected(1))));
        let world=super::WorldIdentity{epoch:3,profile:7};
        let binding=super::SessionBinding::new(world,super::GUEST_PEER,1).unwrap();
        let request=super::transport::encode_industry_view_request(binding).unwrap();
        assert!(link.try_send_industry_view(1,request.clone()));
        assert!(!link.try_send_industry_view(1,request.clone()));
        assert!(link.try_send_story(1,vec![4]));
        assert!(link.send(1,vec![5]).is_ok());
        assert_eq!(worker.rx.try_recv().unwrap().frame.bytes,vec![5]);
        assert_eq!(worker.story_rx.try_recv().unwrap().frame.bytes,vec![4]);
        assert_eq!(worker.industry_view_rx.try_recv().unwrap().frame.bytes,request);
        assert!(worker.try_industry_view_event(1,&request));
        assert!(!worker.try_industry_view_event(1,&request));
        let mut oversized=request.clone();
        oversized.resize(super::transport::MAX_INDUSTRY_VIEW_WIRE_BYTES+1,0);
        assert!(!worker.try_industry_view_event(1,&oversized));
        worker.publish_terminal(super::NetEvent::Closed(1,"fixture retirement".into())).unwrap();
        assert!(matches!(link.event(),Some(super::NetEvent::Closed(1,_))));
        worker.drain_retired_outgoing(1).unwrap();
        assert!(worker.event(super::NetEvent::Connected(2)).is_ok());
        assert!(matches!(link.event(),Some(super::NetEvent::Connected(2))));
        assert!(matches!(link.event(),Some(super::NetEvent::Packet(1,frame)) if frame.bytes==request));
        assert!(!worker.stopped());
        assert_eq!(link.disconnect.load(super::Ordering::Acquire),0);
    }
    #[test]
    fn story_slot_is_independent_and_bounded(){
        let(link,worker)=super::link_pair();
        worker.event(super::NetEvent::Connected(1)).unwrap();
        assert!(matches!(link.event(),Some(super::NetEvent::Connected(1))));
        assert!(link.try_send_story(1,vec![1]));
        assert!(!link.try_send_story(1,vec![2]));
        assert!(link.send(1,vec![3]).is_ok());
        assert!(link.try_send_presentation(1,vec![4]));
        assert!(link.try_send_status(1,vec![5]));
        assert_eq!(worker.rx.try_recv().unwrap().frame.bytes,vec![3]);
        assert_eq!(worker.pose_rx.try_recv().unwrap().frame.bytes,vec![4]);
        assert_eq!(worker.status_rx.try_recv().unwrap().frame.bytes,vec![5]);
        assert_eq!(worker.story_rx.try_recv().unwrap().frame.bytes,vec![1]);
        assert_eq!(link.disconnect.load(super::Ordering::Acquire),0);
        assert!(link.try_send_story(1,vec![6]));
        let optional=b"FRSTORY1-current";
        assert!(worker.try_story_event(1,optional));
        assert!(!worker.try_story_event(1,optional));
        let mut oversized=optional.to_vec();oversized.resize(super::transport::MAX_STORY_PACKET_BYTES+1,0);
        assert!(!worker.try_story_event(1,&oversized));
        worker.publish_terminal(super::NetEvent::Closed(1,"fixture retirement".into())).unwrap();
        assert!(matches!(link.event(),Some(super::NetEvent::Closed(1,_))));
        worker.drain_retired_outgoing(1).unwrap();
        assert!(worker.event(super::NetEvent::Connected(2)).is_ok());
        assert!(matches!(link.event(),Some(super::NetEvent::Connected(2))));
        assert!(matches!(link.event(),Some(super::NetEvent::Packet(1,frame)) if frame.bytes==optional));
        assert!(!worker.stopped());
    }
    #[test]
    fn explicit_transport_scope_and_private_ticket_are_fail_closed() {
        use super::{JoinTicket,TransportScope,WorldIdentity};
        use std::net::SocketAddrV4;
        let local = TransportScope::LocalOnly;
        let lan = TransportScope::TrustedLan;
        let addr = |s: &str| s.parse::<SocketAddrV4>().unwrap();
        let world = WorldIdentity { epoch: 1, profile: 2 };
        let token = "0123456789abcdef0123456789abcdef";
        assert_eq!(TransportScope::default(),local);
        assert!(local.validate_bind(addr("127.0.0.1:0")).is_ok());
        assert!(local.validate_join(addr("127.0.0.1:0")).is_err());
        for s in ["10.1.2.3:0","172.16.0.1:9","172.31.255.1:9","192.168.1.4:9"] {
            assert!(lan.validate_bind(addr(s)).is_ok());
            assert!(local.validate_bind(addr(s)).is_err());
        }
        for s in ["0.0.0.0:0","127.0.0.1:9","8.8.8.8:9","100.64.1.2:9","169.254.1.2:9","172.32.0.1:9","224.1.2.3:9","255.255.255.255:9"] {
            assert!(lan.validate_bind(addr(s)).is_err());
        }
        assert!(lan.validate_join(addr("192.168.1.4:0")).is_err());
        assert!(JoinTicket::from_hex(addr("192.168.1.4:9"),world,token).is_err());
        let ticket=JoinTicket::from_hex_scoped(addr("192.168.1.4:9"),world,token,lan).unwrap();
        assert_eq!(ticket.scope(),lan);
        assert!(ticket.matches(&ticket.auth()));
        assert!(!format!("{ticket:?}").contains(token));
        assert!(!lan.peer_allowed("[::1]:9".parse().unwrap()));
        assert!(!lan.peer_allowed("100.64.1.2:9".parse().unwrap()));
    }
    use super::super::thaw::FINE_FACE_RESOLUTION;
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
        time::Instant,
    };
    static UNIQUE: AtomicU64 = AtomicU64::new(0);
    struct TempBalance(PathBuf);
    impl TempBalance {
        fn new() -> Self {
            let folder = std::env::temp_dir().join(format!(
                "forest-coop-balance-{}-{}",
                std::process::id(),
                UNIQUE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&folder).unwrap();
            let output = Command::new("git")
                .args([
                    "-C",
                    env!("CARGO_MANIFEST_DIR"),
                    "show",
                    "HEAD:assets/balancing.toml",
                ])
                .output()
                .unwrap();
            assert!(output.status.success());
            fs::write(folder.join("balancing.toml"), output.stdout).unwrap();
            Self(folder)
        }
    }
    impl Drop for TempBalance {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("balancing.toml"));
            let _ = fs::remove_file(self.0.join("coop.forest-preview"));
            let _ = fs::remove_file(self.0.join("coop-resume.bin"));
            let _ = fs::remove_dir(&self.0);
        }
    }
    fn aim(direction: DVec3, reach: f64, index: usize) -> PeerAim {
        PeerAim {
            eye_m: DVec3::new(0.0, reach, 0.0),
            contact_m: DVec3::ZERO,
            ground_direction: direction,
            visible_ground: true,
            tool_index: index,
        }
    }
    fn world() -> WorldIdentity {
        WorldIdentity {
            epoch: 7,
            profile: 42,
        }
    }
    fn host(balance: &ForestEconomy) -> PreviewCoopHost {
        PreviewCoopHost::bind(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            world(),
            FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap(),
            balance,
        )
        .unwrap()
    }
    fn pump(
        host: &mut PreviewCoopHost,
        guest: &mut PreviewCoopGuest,
        economy: &mut ForestEconomy,
        mut done: impl FnMut(&PreviewCoopHost, &PreviewCoopGuest, &[HostEvent], &[GuestEvent]) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let h = host.poll(0.0, economy);
            let g = guest.poll();
            assert!(
                !h.iter().any(|e| matches!(e, HostEvent::Error(_))),
                "host events {h:?}"
            );
            assert!(
                !g.iter().any(|e| matches!(e, GuestEvent::Error(_))),
                "guest events {g:?}"
            );
            if done(host, guest, &h, &g) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "Forest local preview poll timed out: host={:?} guest={:?} h={h:?} g={g:?}",
                host.active_binding(),
                guest.binding()
            );
            thread::sleep(Duration::from_millis(2));
        }
    }
    #[test]
    fn terminal_mailbox_preserves_reliable_order_and_full_is_not_listener_shutdown(){
        let(link,worker)=link_pair();
        worker.event(NetEvent::Connected(1)).unwrap();
        for i in 1..QUEUE_MESSAGES{
            worker.event(NetEvent::Packet(1,worker.inbound.reserve(vec![i as u8]).unwrap())).unwrap();
        }
        assert!(worker.event(NetEvent::Packet(1,worker.inbound.reserve(vec![255]).unwrap())).is_err());
        assert!(!worker.stopped()&&link.alive());
        worker.publish_terminal(NetEvent::Closed(1,"queue full".into())).unwrap();
        assert!(worker.publish_terminal(NetEvent::Closed(1,"duplicate".into())).is_err());
        assert!(matches!(link.event(),Some(NetEvent::Connected(1))));
        for i in 1..QUEUE_MESSAGES{
            assert!(matches!(link.event(),Some(NetEvent::Packet(1,frame)) if frame.bytes==vec![i as u8]));
        }
        assert!(matches!(link.event(),Some(NetEvent::Closed(1,_))));
        assert!(worker.await_retirement());worker.drain_retired_outgoing(1).unwrap();
        worker.event(NetEvent::Connected(2)).unwrap();
        assert!(matches!(link.event(),Some(NetEvent::Connected(2))));
        assert!(link.event().is_none());
        assert_eq!(worker.inbound.used.load(Ordering::Acquire),0);
    }
    #[test]
    fn paged_aux_abort_outside_poll_retires_once_then_new_authenticated_guest(){
        let assets=TempBalance::new();let mut money=ForestEconomy::load(&assets.0,false).unwrap();
        money.enable_compact_paid_area().unwrap();
        let mut host=PreviewCoopHost::bind_compact_scoped(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),world(),
            FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap(),&money,TransportScope::LocalOnly).unwrap();
        host.install_paged_ground_support(world()).unwrap();
        // Actual confirmed Host receipt before a peer ever connects; no fake
        // zero-wallet proof for paid owner preservation.
        host.set_peer_aim(HOST_PEER,Some(aim(DVec3::X,0.4,0))).unwrap();
        let receipt=host.submit_local(&mut money,DVec3::X).unwrap();assert!(receipt.credited_m2>0.);
        let paid=money.compact_paid_area_bits();let source=host.sequence();
        let ticket=host.join_ticket();let mut guest=PreviewCoopGuest::connect_compact(ticket,2000.,FINE_FACE_RESOLUTION).unwrap();
        guest.install_paged_ground_support(world()).unwrap();
        pump(&mut host,&mut guest,&mut money,|h,_,_,_|h.active_binding().is_some());
        let first=host.active_binding().unwrap();
        // Simulates the actual selected auxiliary error owner calling abort
        // between frame polls; no worker event or new socket is fabricated.
        host.abort_paged_aux(first).unwrap();assert!(host.active_binding().is_none());
        let events=host.poll(0.,&mut money);
        assert_eq!(events.iter().filter(|e|matches!(e,HostEvent::Disconnected(_))).count(),1);
        assert!(!events.iter().any(|e|matches!(e,HostEvent::Error(_))));
        assert!(host.abort_paged_aux(first).is_err());
        let mut guest2=PreviewCoopGuest::connect_compact(ticket,2000.,FINE_FACE_RESOLUTION).unwrap();
        guest2.install_paged_ground_support(world()).unwrap();
        let mut duplicate=0;
        pump(&mut host,&mut guest2,&mut money,|h,_,events,_|{
            duplicate+=events.iter().filter(|e|matches!(e,HostEvent::Disconnected(_))).count();
            h.active_binding().is_some_and(|b|b.session>first.session)
        });
        assert_eq!(duplicate,0);assert_eq!(host.sequence(),source);
        assert_eq!(money.compact_paid_area_bits(),paid);assert!(host.link.alive());
    }
    #[test]
    fn actual_socket_full_ingress_retires_peer_and_listener_accepts_fresh_join(){
        let assets=TempBalance::new();let mut money=ForestEconomy::load(&assets.0,false).unwrap();
        money.enable_compact_paid_area().unwrap();
        let mut host=PreviewCoopHost::bind_compact_scoped(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),world(),
            FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap(),&money,TransportScope::LocalOnly).unwrap();
        host.set_peer_aim(HOST_PEER,Some(aim(DVec3::X,0.4,0))).unwrap();
        assert!(host.submit_local(&mut money,DVec3::X).unwrap().credited_m2>0.);
        let paid=money.compact_paid_area_bits();let source=host.sequence();let ticket=host.join_ticket();
        // Loopback only. Deliberately pause main polling while real reliable
        // ingress fills its finite queue. These read-control frames create
        // no receipt, and the overflowed frame is never admitted.
        let mut socket=client_handshake(ticket).unwrap();
        let binding=SessionBinding::new(world(),GUEST_PEER,1).unwrap();
        let request=transport::encode_guest(binding,&GuestRequest::EnablePoseReplication).unwrap();
        for _ in 0..=QUEUE_MESSAGES{if socket.send(Message::Binary(request.clone().into())).is_err(){break;}}
        let deadline=Instant::now()+Duration::from_secs(8);
        while !host.link.terminal.lock().unwrap().is_some(){
            assert!(Instant::now()<deadline,"real full queue did not retire socket");thread::sleep(IO_TICK);
        }
        assert!(host.link.alive());drop(socket);
        let mut connected=0;let mut disconnected=0;
        // First real poll admits Connected and enqueues its Welcome even
        // though the worker is waiting on this socket's terminal mailbox.
        for event in host.poll(0.,&mut money){match event{
            HostEvent::Connected(b)=>{assert_eq!(b,binding);connected+=1;},
            HostEvent::Error(e)=>panic!("fixture admission fault: {e}"),_=>{}
        }}
        assert_eq!(connected,1);
        // Fill remaining retired slots while old generation is still the
        // actual admitted one. No data reaches the closed socket. The worker
        // must release ALL reservations before the next real Welcome.
        let mut queued=0;
        while host.link.try_send_paged_reliable(1,vec![42]){queued+=1;}
        assert!(queued>0&&queued<QUEUE_MESSAGES);
        for _ in 0..(QUEUE_MESSAGES/MAX_POLL_EVENTS+3){
            for event in host.poll(0.,&mut money){match event{
                HostEvent::Connected(b)=>{assert_eq!(b,binding);connected+=1;},
                HostEvent::Disconnected(_)=>disconnected+=1,
                HostEvent::Error(e)=>panic!("listener/owner fault after ordinary peer overflow: {e}"),_=>{}
            }}
        }
        assert_eq!((connected,disconnected),(1,1));assert!(host.active_binding().is_none());assert!(host.link.alive());
        assert!(!host.link.try_send_paged_reliable(1,vec![42]));
        assert!(!host.link.try_send_paged_reliable(2,vec![42])); // no speculative new generation
        let mut guest=PreviewCoopGuest::connect_compact(ticket,2000.,FINE_FACE_RESOLUTION).unwrap();
        pump(&mut host,&mut guest,&mut money,|_,g,_,_|g.binding().is_some_and(|b|b.session>binding.session));
        assert_eq!(host.sequence(),source);assert_eq!(guest.sequence(),Some(source));
        assert_eq!(money.compact_paid_area_bits(),paid);
        assert_eq!(guest.replica.as_ref().unwrap().compact_paid_area().unwrap().bits(),paid.unwrap());
    }
    #[test]
    fn compact_actual_socket_welcome_receipt_duplicate_resync_rejoin(){
        let assets=TempBalance::new();
        let mut money=ForestEconomy::load(&assets.0,false).unwrap();
        money.enable_compact_paid_area().unwrap();
        let mut host=PreviewCoopHost::bind_compact_scoped(
            SocketAddrV4::new(Ipv4Addr::LOCALHOST,0),world(),
            FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap(),&money,TransportScope::LocalOnly).unwrap();
        let ticket=host.join_ticket();
        let mut guest=PreviewCoopGuest::connect_compact(ticket,2000.,FINE_FACE_RESOLUTION).unwrap();
        pump(&mut host,&mut guest,&mut money,|_,g,_,_|g.binding().is_some());
        assert!(guest.surface().unwrap().is_compact());
        let first=guest.binding().unwrap();
        guest.send_heat(DVec3::X).unwrap(); // true denied zero operation
        pump(&mut host,&mut guest,&mut money,|h,g,_,_|h.sequence()==1&&g.sequence()==Some(1));
        assert_eq!(money.compact_paid_area_bits(),Some((0,0)));
        host.set_peer_aim(GUEST_PEER,Some(aim(DVec3::X,0.4,0))).unwrap();
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host,&mut guest,&mut money,|h,g,_,_|h.sequence()==2&&g.sequence()==Some(2));
        let paid=money.compact_paid_area_bits().unwrap();
        assert!(money.area()>0.);
        assert_eq!(host.compact_authority().unwrap().compact_paid_area().unwrap().bits(),paid);
        assert_eq!(guest.replica.as_ref().unwrap().compact_paid_area().unwrap().bits(),paid);
        guest.retry_last_heat().unwrap();
        pump(&mut host,&mut guest,&mut money,|_,_,_,g|g.iter().any(|e|matches!(e,GuestEvent::Acknowledged{accepted_through:2})));
        assert_eq!(money.compact_paid_area_bits(),Some(paid));
        guest.request_resume().unwrap();
        pump(&mut host,&mut guest,&mut money,|_,g,_,events|!g.recovering&&events.iter().any(|e|matches!(e,GuestEvent::Recovered{sequence:2})));
        assert_eq!(guest.replica.as_ref().unwrap().compact_paid_area().unwrap().bits(),paid);
        guest.reconnect(ticket).unwrap();
        pump(&mut host,&mut guest,&mut money,|_,g,_,_|g.binding().is_some_and(|b|b.session>first.session));
        assert_eq!(guest.replica.as_ref().unwrap().compact_paid_area().unwrap().bits(),paid);
        assert_eq!(money.compact_paid_area_bits(),Some(paid));
        assert_eq!(host.sequence(),2);
    }
    #[test]
    fn pose_opt_in_and_discontinuous_lane_fail_closed_actual_socket() {
        use transport::BodyPose;
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, false).unwrap();
        let mut host = host(&money);
        let ticket = host.join_ticket();
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });
        let binding = guest.binding().unwrap();
        // Structural-only protocol fixture: actual movement/camera is covered
        // by the distinct full globe controller acceptance.
        let p = BodyPose {
            foot_body: [0., 2000., 0.],
            heading: [1., 0., 0.],
            camera_origin: [0., 2001.68, 0.],
            camera_forward: [1., 0., 0.],
            camera_up: [0., 1., 0.],
            camera_right: [0., 0., 1.],
            grounded: true,
            crouched: false,
        };
        let pose = HostPoseSnapshot {
            sequence: 0,
            host_tick: 1,
            guest_accepted_through: 0,
            guest_simulated_through: 0,
            host: p,
            guest: p,
        };
        assert!(!host.publish_pose(binding, pose).unwrap());
        assert!(guest.confirmed_pose().is_none());
        guest.enable_pose_replication().unwrap();
        pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
            h.pose_enabled
        });
        assert!(host.publish_pose(binding, pose).unwrap());
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.confirmed_pose().is_some()
        });
        assert_eq!(guest.confirmed_pose().unwrap().sequence, 1);
        // A forged discontinuity on trusted socket must not leave the old pose
        // visible or affect the authoritative paid ledger.
        host.send_active(&HostPacket::PoseSnapshot(HostPoseSnapshot {
            sequence: 3,
            host_tick: 2,
            ..pose
        }))
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let _ = host.poll(0., &mut money);
            let events = guest.poll();
            if events
                .iter()
                .any(|e| matches!(e,GuestEvent::Error(s) if s.contains("discontinuous")))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert!(guest.binding().is_none() && guest.confirmed_pose().is_none());
        assert_eq!(host.sequence(), 0);
        assert_eq!(money.area(), 0.);
        println!(
            "E249_POSE_WIRE_COMPAT opt_in_required=true discontinuity_closed=true stale_pose_hidden=true no_receipt=true"
        );
    }

    #[test]
    fn actual_socket_movement_gap_closes_session_without_heat_or_event() {
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, false).unwrap();
        let mut host = host(&money);
        let ticket = host.join_ticket();
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });
        // Bypass normal sender sequence intentionally; this is a genuine wire frame.
        let request = GuestRequest::Movement(GuestMovementIntent {
            sequence: 2,
            forward: 1.,
            right: 0.,
            sprint: false,
            crouch: false,
            jump_pressed: false,
            yaw_rad: 0.,
            pitch_rad: 0.,
        });
        guest.send(&request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let events = host.poll(0., &mut money);
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, HostEvent::Movement { .. } | HostEvent::Heat(_)))
            );
            let _ = guest.poll();
            if events
                .iter()
                .any(|e| matches!(e,HostEvent::Error(s) if s.contains("movement sequence gap")))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert!(host.active_binding().is_none());
        assert_eq!(host.sequence(), 0);
        assert_eq!(money.area(), 0.);
        println!("E249_MOVEMENT_GAP actual_socket=true closed=true movement_event=0 heat_seq=0");
    }

    #[test]
    fn actual_socket_observer_is_once_per_authority_sequence_not_recovery() {
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, false).unwrap();
        let mut host = host(&money);
        let ticket = host.join_ticket();
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });
        let mut observed = Vec::new();
        // Missing trusted aim produces a real accepted zero-area sequence.
        guest.send_heat(DVec3::X).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.sequence() != Some(1) {
            for event in host.poll_observed(0.0, &mut money, |after, delta, before| {
                assert_eq!(before.len(), delta.frost.changed_tiles.len());
                assert_eq!(after.snapshot().tiles.len(), 0);
                observed.push((delta.sequence, delta.frost.newly_thawed_m2));
            }) {
                assert!(!matches!(event, HostEvent::Error(_)));
            }
            for event in guest.poll() {
                assert!(!matches!(event, GuestEvent::Error(_)));
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(observed, vec![(1, 0.0)]);
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::X, 0.4, 0)))
            .unwrap();
        guest.send_heat(DVec3::X).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.sequence() != Some(2) {
            for event in host.poll_observed(0.0, &mut money, |after, delta, before| {
                assert_eq!(before.len(), delta.frost.changed_tiles.len());
                assert!(!before.is_empty());
                assert!(!after.snapshot().tiles.is_empty());
                observed.push((delta.sequence, delta.frost.newly_thawed_m2));
            }) {
                assert!(!matches!(event, HostEvent::Error(_)));
            }
            guest.poll();
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(observed.len(), 2);
        assert_eq!(observed[1].0, 2);
        assert!((0.0099..=0.01).contains(&observed[1].1));
        let paid = money.area();
        guest.retry_last_heat().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            host.poll_observed(0.0, &mut money, |_, _, _| panic!("duplicate observed"));
            if guest.poll().iter().any(|e| {
                matches!(
                    e,
                    GuestEvent::Acknowledged {
                        accepted_through: 2
                    }
                )
            }) {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(money.area(), paid);
        host.set_peer_aim(HOST_PEER, Some(aim(DVec3::Z, 0.4, 0)))
            .unwrap();
        let local = host
            .submit_local_observed(&mut money, DVec3::Z, |after, delta, before| {
                assert_eq!(before.len(), delta.frost.changed_tiles.len());
                assert!(!after.snapshot().tiles.is_empty());
                observed.push((delta.sequence, delta.frost.newly_thawed_m2));
            })
            .unwrap();
        assert_eq!(observed.len(), 3);
        assert_eq!(observed[2].0, 3);
        assert_eq!(observed[2].1, local.credited_m2);
        assert!((money.area() - observed.iter().map(|(_, area)| area).sum::<f64>()).abs() < 1e-10);
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 3 && g.sequence() == Some(3)
        });
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            host.surface().snapshot()
        );
        guest.disconnect();
        pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
            h.active_binding().is_none()
        });
        guest.reconnect(ticket).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        while guest.sequence() != Some(3) || guest.binding().is_none() {
            host.poll_observed(0.0, &mut money, |_, _, _| panic!("recovery observed"));
            guest.poll();
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            host.surface().snapshot()
        );
    }

    #[test]
    fn real_host_guest_sessions_use_trusted_contact_profile_cadence_and_receipts() {
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, false).unwrap();
        let mut host = host(&money);
        let ticket = host.join_ticket();
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });
        let first = guest.binding().unwrap();
        assert_eq!(first.session, 1);
        // No independently tracked server pose/contact yet: accepted zero, even
        // a valid wire aim may not create authority by itself.
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 1 && g.sequence() == Some(1)
        });
        assert_eq!(money.area(), 0.0);
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::X, 0.7, 0)))
            .unwrap();
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 2 && g.sequence() == Some(2)
        });
        assert_eq!(money.area(), 0.0);
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::X, 0.4, 1)))
            .unwrap();
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 3 && g.sequence() == Some(3)
        });
        assert_eq!(money.area(), 0.0); // unowned server equipment denied
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::X, 0.4, 0)))
            .unwrap();
        guest.send_heat(DVec3::Y).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 4 && g.sequence() == Some(4)
        });
        assert_eq!(money.area(), 0.0); // wrong aim
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 5 && g.sequence() == Some(5)
        });
        let paid = money.area();
        assert!((0.0099..=0.01).contains(&paid));
        // Same immutable command retry produces explicit ACK and no new ledger.
        guest.retry_last_heat().unwrap();
        pump(&mut host, &mut guest, &mut money, |_, _, _, g| {
            g.iter().any(|e| {
                matches!(
                    e,
                    GuestEvent::Acknowledged {
                        accepted_through: 5
                    }
                )
            })
        });
        assert_eq!(money.area(), paid);
        assert_eq!(host.sequence(), 5);
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::Y, 0.4, 0)))
            .unwrap();
        guest.send_heat(DVec3::Y).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 6 && g.sequence() == Some(6)
        });
        assert_eq!(money.area(), paid); // rapid new ID denied by server clock
        // Host's independently authorized tool is another player cadence.
        host.set_peer_aim(HOST_PEER, Some(aim(DVec3::Z, 0.4, 0)))
            .unwrap();
        let local = host.submit_local(&mut money, DVec3::Z).unwrap();
        assert!((0.0099..=0.01).contains(&local.credited_m2));
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 7 && g.sequence() == Some(7)
        });
        let total = money.area();
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            host.surface().snapshot()
        );
        guest.disconnect();
        pump(&mut host, &mut guest, &mut money, |h, _, _, _| {
            h.active_binding().is_none()
        });
        guest.reconnect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.active_binding().is_some_and(|x| x.session == 2)
                && g.binding().is_some_and(|x| x.session == 2)
        });
        assert_eq!(guest.sequence(), Some(7));
        assert_eq!(guest.area_m2(), Some(total));
        // Fresh socket/session doesn't reset the existing peer cooldown.
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::Y, 0.4, 0)))
            .unwrap();
        assert_eq!(guest.send_heat(DVec3::Y).unwrap(), 1);
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 8 && g.sequence() == Some(8)
        });
        assert_eq!(money.area(), total);
        host.poll(1.0, &mut money);
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::Y, 0.4, 0)))
            .unwrap();
        guest.send_heat(DVec3::Y).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 9 && g.sequence() == Some(9)
        });
        assert!((0.0099..=0.01).contains(&(money.area() - total)));
        assert_eq!(money.area().to_bits(), host.area_m2().to_bits());
        assert_eq!(Some(host.area_m2()), guest.area_m2());
        assert_eq!(
            guest.surface().unwrap().snapshot(),
            host.surface().snapshot()
        );
        guest.request_resume().unwrap();
        pump(&mut host, &mut guest, &mut money, |_, _, _, g| {
            g.iter()
                .any(|e| matches!(e, GuestEvent::Recovered { sequence: 9 }))
        });
        assert_eq!(money.area(), host.area_m2());
        println!(
            "FOREST_PREVIEW_COOP sessions=2 seq={} paid_m2={:.9} duplicate=0 wrong_reach=0 wrong_aim=0 unowned=0 cooldown=0",
            host.sequence(),
            money.area()
        );
    }
    #[test]
    fn upgraded_profile_limits_server_interval_stale_pose_and_queue_bytes() {
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, true).unwrap();
        let mut host = host(&money);
        assert_eq!(money.purchase(2), Ok(true)); // actual staged Feuerzeug, sandbox free
        let (pulse, step) = money.server_pulse_profile(2).unwrap();
        host.set_peer_aim(HOST_PEER, Some(aim(DVec3::X, 0.7, 2)))
            .unwrap();
        let first = host.submit_local(&mut money, DVec3::X).unwrap();
        assert!(first.credited_m2 > 0.0 && first.credited_m2 <= pulse.budget_m2);
        host.set_peer_aim(HOST_PEER, Some(aim(DVec3::Y, 0.7, 2)))
            .unwrap();
        assert_eq!(
            host.submit_local(&mut money, DVec3::Y).unwrap().denial,
            Some(HeatDenial::Cooldown)
        );
        host.poll(step - 0.001, &mut money);
        assert_eq!(
            host.submit_local(&mut money, DVec3::Y).unwrap().denial,
            Some(HeatDenial::Cooldown)
        );
        host.poll(0.001, &mut money);
        let second = host.submit_local(&mut money, DVec3::Y).unwrap();
        assert!(second.credited_m2 > 0.0 && second.credited_m2 <= pulse.budget_m2);
        host.poll(MAX_AIM_AGE_S + 0.01, &mut money);
        assert_eq!(
            host.submit_local(&mut money, DVec3::Y).unwrap().denial,
            Some(HeatDenial::StalePose)
        );
        let mut blocked = aim(DVec3::Z, 0.2, 2);
        blocked.visible_ground = false;
        host.set_peer_aim(HOST_PEER, Some(blocked)).unwrap();
        assert_eq!(
            host.submit_local(&mut money, DVec3::Z).unwrap().denial,
            Some(HeatDenial::NotVisibleGround)
        );
        assert_eq!(host.area_m2().to_bits(), money.area().to_bits());
        let budget = Arc::new(Budget {
            used: AtomicUsize::new(QUEUE_BYTES - 4),
        });
        assert!(budget.reserve(vec![0; 5]).is_err());
        let frame = budget.reserve(vec![0; 4]).unwrap();
        assert_eq!(budget.used.load(Ordering::Acquire), QUEUE_BYTES);
        drop(frame);
        assert_eq!(budget.used.load(Ordering::Acquire), QUEUE_BYTES - 4);
        println!(
            "FOREST_PREVIEW_COOP_UPGRADE configured_step_s={step} budget_m2={} paid_m2={}",
            pulse.budget_m2,
            money.area()
        );
    }
    #[test]
    fn persisted_exact_coop_checkpoint_rejects_mismatches_and_overlap_after_rejoin() {
        use super::super::{preview_persistence, save, terrain::ForestTerrain};
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, false).unwrap();
        let mut host = host(&money);
        let mut guest = PreviewCoopGuest::connect(host.join_ticket()).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });

        // The seam touches two cube faces, so equal receipt totals alone are
        // not proof of replicated geometry. Both independent player gates
        // can act; the second fresh command on the same cap must earn zero.
        let direction = DVec3::new(1.0, 1.0, 0.0).normalize();
        let partial = (direction + DVec3::Z * (0.035 / 2000.0)).normalize();
        host.set_peer_aim(HOST_PEER, Some(aim(direction, 0.4, 0)))
            .unwrap();
        let first = host.submit_local(&mut money, direction).unwrap();
        assert!((0.0099..=0.01).contains(&first.credited_m2));
        let paid_first = money.area();
        let mask_first = host.surface().snapshot();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 1 && g.sequence() == Some(1)
        });
        host.set_peer_aim(GUEST_PEER, Some(aim(direction, 0.4, 0)))
            .unwrap();
        assert_eq!(guest.send_heat(direction).unwrap(), 1);
        let mut zero_received = false;
        pump(&mut host, &mut guest, &mut money, |h, g, events, _| {
            zero_received |= events.iter().any(|e| matches!(e, HostEvent::Heat(action) if action.denial.is_none() && action.credited_m2 == 0.0));
            h.sequence() == 2 && g.sequence() == Some(2)
        });
        assert!(zero_received);
        assert_eq!(money.area().to_bits(), paid_first.to_bits());
        assert_eq!(host.surface().snapshot(), mask_first);
        assert_eq!(guest.surface().unwrap().snapshot(), mask_first);

        // With the full configured breath cadence elapsed, a shifted, partly
        // overlapping cap legitimately pays only its remaining frozen area.
        let (_, cadence) = money.server_pulse_profile(0).unwrap();
        host.poll(cadence, &mut money);
        host.set_peer_aim(GUEST_PEER, Some(aim(partial, 0.4, 0)))
            .unwrap();
        guest.send_heat(partial).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.sequence() == 3 && g.sequence() == Some(3)
        });
        let total = money.area();
        assert!(total > paid_first && total - paid_first < paid_first);
        let canonical = host.surface().snapshot();
        assert_eq!(guest.surface().unwrap().snapshot(), canonical);
        assert_eq!(guest.area_m2().unwrap().to_bits(), total.to_bits());

        // Serialize the actual normal preview save and its separate resume
        // witness, then throw away the original host and wallet. No synthetic
        // balance or in-memory host state survives this restore.
        let earth = ForestTerrain::new(42, 2000.0).unwrap();
        let save_world =
            preview_persistence::preview_world_identity(&earth, DVec3::Y, 140.0, 0.15).unwrap();
        let (save_record, resume) = host.capture_resume(&save_world, &money).unwrap();
        let save_path = assets.0.join("coop.forest-preview");
        let resume_path = assets.0.join("coop-resume.bin");
        save::write_atomic(&save_path, &save_record).unwrap();
        fs::write(&resume_path, postcard::to_stdvec(&resume).unwrap()).unwrap();
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let load = || {
            preview_persistence::load_preview(&save_path, &save_world, &assets.0, false).unwrap()
        };
        let read_resume = || -> PreviewCoopResume {
            postcard::from_bytes(&fs::read(&resume_path).unwrap()).unwrap()
        };
        assert_eq!(read_resume(), resume);
        let mut wrong_profile = read_resume();
        wrong_profile.economy_profile ^= 1;
        assert!(
            PreviewCoopHost::restore_resume(address, world(), &save_world, wrong_profile, load())
                .is_err()
        );
        let mut wrong_wallet = read_resume();
        wrong_wallet.wallet.selected_tool = "feuerstock".into();
        assert!(
            PreviewCoopHost::restore_resume(address, world(), &save_world, wrong_wallet, load())
                .is_err()
        );
        let mut wrong_mask = read_resume();
        // Opposite faces have the same cell solid angles at equal x/y. A
        // geometrically valid different mask with exactly the same area must
        // not resume against this save, even though replica validation alone
        // accepts it (and its scalar matches the wallet).
        use super::super::thaw::FrostFace;
        for tile in &mut wrong_mask.snapshot.frost.tiles {
            tile.key.face = match tile.key.face {
                FrostFace::PosX => FrostFace::NegX,
                FrostFace::NegX => FrostFace::PosX,
                FrostFace::PosY => FrostFace::NegY,
                FrostFace::NegY => FrostFace::PosY,
                FrostFace::PosZ => FrostFace::NegZ,
                FrostFace::NegZ => FrostFace::PosZ,
            };
        }
        wrong_mask.snapshot.frost.tiles.sort_by_key(|tile| tile.key);
        assert_ne!(wrong_mask.snapshot.frost, canonical);
        let different_valid_replica = FrostHost::restore(wrong_mask.snapshot.clone()).unwrap();
        assert_eq!(different_valid_replica.area_m2().to_bits(), total.to_bits());
        assert!(
            PreviewCoopHost::restore_resume(address, world(), &save_world, wrong_mask, load())
                .is_err()
        );
        assert!(
            PreviewCoopHost::restore_resume(
                address,
                WorldIdentity {
                    epoch: 99,
                    ..world()
                },
                &save_world,
                read_resume(),
                load()
            )
            .is_err()
        );
        let balance = money.balance();
        guest.disconnect();
        drop(host);
        drop(money);
        let (mut host, mut money) =
            PreviewCoopHost::restore_resume(address, world(), &save_world, read_resume(), load())
                .unwrap();
        assert_eq!(money.area().to_bits(), total.to_bits());
        assert_eq!(money.balance().to_bits(), balance.to_bits());
        assert_eq!(host.surface().snapshot(), canonical);
        guest.reconnect(host.join_ticket()).unwrap();
        pump(&mut host, &mut guest, &mut money, |h, g, _, _| {
            h.active_binding().is_some_and(|x| x.session == 2)
                && g.binding().is_some_and(|x| x.session == 2)
        });
        assert_eq!(guest.sequence(), Some(3));
        assert_eq!(guest.surface().unwrap().snapshot(), canonical);
        host.poll(cadence, &mut money);
        host.set_peer_aim(GUEST_PEER, Some(aim(partial, 0.4, 0)))
            .unwrap();
        assert_eq!(guest.send_heat(partial).unwrap(), 1);
        let mut restored_zero = false;
        pump(&mut host, &mut guest, &mut money, |h, g, events, _| {
            restored_zero |= events.iter().any(|e| matches!(e, HostEvent::Heat(action) if action.denial.is_none() && action.credited_m2 == 0.0));
            h.sequence() == 4 && g.sequence() == Some(4)
        });
        assert!(restored_zero);
        assert_eq!(money.area().to_bits(), total.to_bits());
        assert_eq!(money.balance().to_bits(), balance.to_bits());
        assert_eq!(host.surface().snapshot(), canonical);
        assert_eq!(guest.surface().unwrap().snapshot(), canonical);
        println!(
            "FOREST_PREVIEW_COOP_DISK_REJOIN first={paid_first:.9} partial={:.9} total={total:.9} overlap=0 restored_overlap=0 exact_mask=true resume_mismatches_rejected=4",
            total - paid_first
        );
    }

    #[test]
    fn private_ticket_and_same_world_restore_guard() {
        let assets = TempBalance::new();
        let mut money = ForestEconomy::load(&assets.0, true).unwrap();
        assert!(
            PreviewCoopHost::bind(
                SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0),
                world(),
                FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap(),
                &money
            )
            .is_err()
        );
        let mut host = host(&money);
        let ticket = host.join_ticket();
        let hex = ticket.token_hex();
        assert_eq!(hex.len(), 32);
        assert!(!format!("{ticket:?}").contains(&hex));
        let wrong = JoinTicket::from_hex(ticket.address, ticket.world, &"00".repeat(16)).unwrap();
        let mut unauth = PreviewCoopGuest::connect(wrong).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while unauth.link.alive() && Instant::now() < end {
            host.poll(0.0, &mut money);
            unauth.poll();
            thread::sleep(Duration::from_millis(5));
        }
        assert!(host.active_binding().is_none() && unauth.binding().is_none());
        let mut guest = PreviewCoopGuest::connect(ticket).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.binding().is_some()
        });
        host.set_peer_aim(GUEST_PEER, Some(aim(DVec3::X, 0.3, 0)))
            .unwrap();
        guest.send_heat(DVec3::X).unwrap();
        pump(&mut host, &mut guest, &mut money, |_, g, _, _| {
            g.sequence() == Some(1)
        });
        let snapshot = host.snapshot();
        let paid = money.area();
        guest.disconnect();
        drop(host);
        let wrong_wallet = ForestEconomy::load(&assets.0, true).unwrap();
        assert!(
            PreviewCoopHost::restore(
                SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
                snapshot.clone(),
                &wrong_wallet
            )
            .is_err()
        );
        let mut restored =
            PreviewCoopHost::restore(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0), snapshot, &money)
                .unwrap();
        let new_ticket = restored.join_ticket();
        guest.reconnect(new_ticket).unwrap();
        pump(&mut restored, &mut guest, &mut money, |h, g, _, _| {
            h.active_binding().is_some_and(|x| x.session == 2)
                && g.binding().is_some_and(|x| x.session == 2)
        });
        assert_eq!(guest.area_m2(), Some(paid));
        restored
            .set_peer_aim(GUEST_PEER, Some(aim(DVec3::Y, 0.3, 0)))
            .unwrap();
        guest.send_heat(DVec3::Y).unwrap();
        pump(&mut restored, &mut guest, &mut money, |_, g, _, _| {
            g.sequence() == Some(2)
        });
        assert_eq!(money.area(), paid); // restarted cooldown is conservatively locked
        assert!(
            guest
                .reconnect(JoinTicket {
                    world: WorldIdentity {
                        epoch: 99,
                        profile: 42
                    },
                    ..new_ticket
                })
                .is_err()
        );
        println!(
            "FOREST_PREVIEW_COOP_RESTORE old_session=1 new_session=2 area_unchanged={paid:.9} invalid_token_rejected=true"
        );
    }
}

#[cfg(test)]
mod local_split_source_regressions{
    use super::*;
    #[test]
    fn in_process_link_has_bounded_ingress_and_no_outbound_worker(){
        let link=Link::local_only();
        assert!(link.local_selected()&&link.local_idle()&&link.alive());
        // The channel receiver was dropped; local presentation returns
        // without routing a paid/visual packet into a network worker.
        assert!(link.send(1,vec![42]).is_ok());
        for i in 1..=16{link.local_queue(NetEvent::Connected(i)).unwrap();}
        assert!(link.local_queue(NetEvent::Connected(17)).is_err());
        for i in 1..=16{assert!(matches!(link.event(),Some(NetEvent::Connected(x)) if x==i));}
        assert!(link.local_idle());
        assert!(link.local_packet(1,vec![0;1025]).is_err());
    }
}
