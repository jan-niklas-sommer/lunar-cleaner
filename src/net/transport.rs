//! WebSocket-Verbindung zwischen Host und genau einem Gast.
//!
//! Kennt weder Bevy noch die Spielwelt. Alle Netzwerkarbeit läuft in eigenen
//! Threads; `send` und `poll` kehren sofort zurück. Der Host lauscht nur auf
//! 127.0.0.1, von außen erreichbar wird er über einen Tunnel.
//!
//! Ablauf nach dem WebSocket-Handshake: Der Gast schickt als erste Nachricht
//! `eisplanet/1 CODE`, der Host antwortet mit `ok` oder `nein GRUND`. Erst danach
//! fließen Spielnachrichten (binär, große in Stücken).

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tungstenite::client::IntoClientRequest;
use tungstenite::error::TlsError;
use tungstenite::protocol::frame::Frame;
use tungstenite::protocol::frame::coding::{CloseCode, Data, OpCode};
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

/// Größte erlaubte Einzelnachricht.
pub const MAX_MESSAGE: usize = 64 << 20;

const HELLO: &str = "eisplanet/2";
/// Ohne leicht verwechselbare Zeichen (0/O, 1/I/L).
const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
const CODE_LEN: usize = 8;
const CODE_VALID: Duration = Duration::from_secs(15 * 60);
const MAX_FAILS: u32 = 20;
const MAX_FAIL_DELAY: Duration = Duration::from_secs(4);

/// Frist des Hosts für Handshake und Code eines Neuankömmlings.
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);
/// Frist des Gasts je Abschnitt: Verbindungsaufbau, danach Antwort auf den Code.
const JOIN_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_PENDING: usize = 8;

const PING_EVERY: Duration = Duration::from_secs(3);
const DEAD_AFTER: Duration = Duration::from_secs(15);
/// So lange darf ein Gast schweigen, wenn jemand mit gültigem Code wartet.
/// Muss über `PING_EVERY` liegen.
const TAKEOVER_AFTER: Duration = Duration::from_secs(5);

const FRAGMENT: usize = 64 << 10;
const WRITE_BUDGET: usize = 1 << 20;
const QUEUE_BYTES: usize = 2 * MAX_MESSAGE;
const QUEUE_MESSAGES: usize = 8192;
const IDLE_SLEEP: Duration = Duration::from_millis(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportEvent {
    Connected,
    Message(Vec<u8>),
    /// Eine bestehende Verbindung ist beendet. Beim Host ist der Platz damit frei.
    Disconnected {
        reason: String,
    },
    /// Beim Gast vor `Connected`: Der Beitritt ist endgültig gescheitert.
    Error(String),
}

/// Host oder Gast. Verbindungsstatus und `send` beziehen sich immer auf den Stand
/// des letzten `poll`: Nachrichten gehen nie an einen Gast, dessen `Connected`
/// noch nicht abgeholt wurde.
pub struct Transport {
    stop: Arc<AtomicBool>,
    events: Mutex<Receiver<Internal>>,
    events_tx: Sender<Internal>,
    link: Option<Arc<Link>>,
    workers: Arc<AtomicUsize>,
    host: Option<HostSide>,
}

struct HostSide {
    port: u16,
    shared: Arc<HostShared>,
    listener: Option<JoinHandle<()>>,
}

enum Internal {
    Connected(Arc<Link>),
    Message(Vec<u8>),
    Disconnected(String),
    Error(String),
}

impl Transport {
    /// Bindet 127.0.0.1:`port` (0 = freier Port) und stellt einen Einladungscode aus.
    pub fn host(port: u16) -> Result<Transport, String> {
        let code = random_code()?;
        let bind_error = |e: io::Error| match e.kind() {
            io::ErrorKind::AddrInUse => {
                format!("Port {port} ist bereits belegt. Läuft das Spiel schon?")
            }
            _ => format!("Port {port} lässt sich nicht öffnen: {e}"),
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(bind_error)?;
        listener.set_nonblocking(true).map_err(bind_error)?;
        let port = listener.local_addr().map_err(bind_error)?.port();

        let mut transport = Transport::empty();
        let shared = Arc::new(HostShared {
            stop: transport.stop.clone(),
            workers: transport.workers.clone(),
            state: Mutex::new(HostState {
                invite: Invite::new(Some(code), Instant::now()),
                guest: None,
            }),
        });
        let events = transport.events_tx.clone();
        let thread_shared = shared.clone();
        let handle = thread::Builder::new()
            .name("koop-host".into())
            .spawn(move || listen(listener, thread_shared, events))
            .map_err(|e| format!("Der Koop-Server konnte nicht starten: {e}"))?;
        transport.host = Some(HostSide {
            port,
            shared,
            listener: Some(handle),
        });
        Ok(transport)
    }

    /// Kehrt sofort zurück. `poll` liefert später `Connected` oder `Error`.
    pub fn join(address: &str, code: &str) -> Transport {
        let transport = Transport::empty();
        if crate::test_world::is_isolated() && !crate::test_world::loopback_only_address(address) {
            let _ = transport.events_tx.send(Internal::Error(
                "Testwelten erlauben nur lokale Koop-Verbindungen.".into(),
            ));
            return transport;
        }
        let (address, code) = (address.to_owned(), normalize_code(code));
        let events = transport.events_tx.clone();
        let stop = transport.stop.clone();
        let worker = Worker::new(&transport.workers);
        let spawned = thread::Builder::new()
            .name("koop-gast".into())
            .spawn(move || {
                let _worker = worker;
                if let Err(reason) = run_guest(&address, &code, stop, &events) {
                    let _ = events.send(Internal::Error(reason));
                }
            });
        if let Err(e) = spawned {
            let text = format!("Die Verbindung konnte nicht starten: {e}");
            let _ = transport.events_tx.send(Internal::Error(text));
        }
        transport
    }

    fn empty() -> Transport {
        let (events_tx, events) = mpsc::channel();
        Transport {
            stop: Arc::default(),
            events: Mutex::new(events),
            events_tx,
            link: None,
            workers: Arc::default(),
            host: None,
        }
    }

    pub fn is_host(&self) -> bool {
        self.host.is_some()
    }

    pub fn is_connected(&self) -> bool {
        self.link.is_some()
    }

    pub fn local_port(&self) -> Option<u16> {
        self.host.as_ref().map(|h| h.port)
    }

    /// Aktueller Code des Hosts. `None` beim Gast sowie nach Ablauf oder Sperrung;
    /// dann hilft `new_invite`.
    pub fn invite_code(&self) -> Option<String> {
        let state = lock(&self.host.as_ref()?.shared.state);
        let usable = state.guest.is_some() || Instant::now() < state.invite.valid_until;
        state.invite.code.clone().filter(|_| usable)
    }

    /// Stellt einen neuen Code aus, der alte gilt sofort nicht mehr. Ein bereits
    /// verbundener Gast bleibt verbunden. Beim Gast und bei einem Fehler der
    /// Zufallsquelle ist das Ergebnis leer.
    pub fn new_invite(&mut self) -> String {
        let Some(host) = &self.host else {
            return String::new();
        };
        let code = match random_code() {
            Ok(code) => Some(code),
            Err(e) => {
                let _ = self.events_tx.send(Internal::Error(e));
                None
            }
        };
        lock(&host.shared.state).invite = Invite::new(code.clone(), Instant::now());
        code.unwrap_or_default()
    }

    /// Reiht eine Nachricht ein. Ohne Verbindung wird sie verworfen. Kommt die
    /// Gegenseite dauerhaft nicht hinterher, wird die Verbindung getrennt.
    pub fn send(&self, message: Vec<u8>) {
        let Some(link) = &self.link else { return };
        if message.len() > MAX_MESSAGE {
            let text = format!(
                "Eine Nachricht mit {} MB ist zu groß und wurde nicht gesendet.",
                message.len() >> 20
            );
            let _ = self.events_tx.send(Internal::Error(text));
            return;
        }
        if link.overflow.load(SeqCst) {
            return;
        }
        if !link.outgoing.add(message.len()) {
            link.overflow.store(true, SeqCst);
            return;
        }
        let _ = link.queue.send(message);
    }

    pub fn poll(&mut self) -> Vec<TransportEvent> {
        if self.stop.load(SeqCst) {
            return Vec::new();
        }
        let events = self
            .events
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let mut result = Vec::new();
        while let Ok(event) = events.try_recv() {
            result.push(match event {
                Internal::Connected(link) => {
                    self.link = Some(link);
                    TransportEvent::Connected
                }
                Internal::Message(data) => {
                    // Nachrichten liegen immer zwischen Connected und Disconnected
                    // ihrer eigenen Verbindung.
                    if let Some(link) = &self.link {
                        link.incoming.remove(data.len());
                    }
                    TransportEvent::Message(data)
                }
                Internal::Disconnected(reason) => {
                    self.link = None;
                    TransportEvent::Disconnected { reason }
                }
                Internal::Error(text) => TransportEvent::Error(text),
            });
        }
        result
    }

    /// Beendet die Sitzung. Der Port ist danach frei, noch nicht Gesendetes
    /// verfällt. Wartet höchstens rund 100 ms, damit die Gegenseite die
    /// Abmeldung noch erhält.
    pub fn close(&mut self) {
        self.stop.store(true, SeqCst);
        self.link = None;
        if let Some(listener) = self.host.as_mut().and_then(|h| h.listener.take()) {
            let _ = listener.join();
        }
        let deadline = Instant::now() + Duration::from_millis(100);
        while self.workers.load(SeqCst) > 0 && Instant::now() < deadline {
            thread::sleep(IDLE_SLEEP);
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Zählt laufende Verbindungs-Threads, auch wenn einer in Panik endet.
struct Worker(Arc<AtomicUsize>);

impl Worker {
    fn new(count: &Arc<AtomicUsize>) -> Worker {
        count.fetch_add(1, SeqCst);
        Worker(count.clone())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

// ---------------------------------------------------------------- Einladung

struct Invite {
    /// `None` nach zu vielen Fehlversuchen.
    code: Option<String>,
    valid_until: Instant,
    fails: u32,
    next_try: Instant,
}

#[derive(Debug, PartialEq)]
enum Check {
    Ok,
    /// Nach einem Fehlversuch läuft noch die Wartezeit.
    Wait,
    Wrong,
    /// Dieser Fehlversuch hat den Code gesperrt.
    JustLocked,
    Locked,
    Expired,
}

impl Invite {
    fn new(code: Option<String>, now: Instant) -> Invite {
        Invite {
            code,
            valid_until: now + CODE_VALID,
            fails: 0,
            next_try: now,
        }
    }

    fn check(&mut self, candidate: &str, now: Instant) -> Check {
        let Some(code) = &self.code else {
            return Check::Locked;
        };
        if now < self.next_try {
            return Check::Wait;
        }
        if same_code(code, candidate) {
            return if now < self.valid_until {
                Check::Ok
            } else {
                Check::Expired
            };
        }
        self.fails += 1;
        if self.fails >= MAX_FAILS {
            self.code = None;
            return Check::JustLocked;
        }
        let delay = Duration::from_millis(250 << (self.fails - 1).min(4));
        self.next_try = now + delay.min(MAX_FAIL_DELAY);
        Check::Wrong
    }

    /// Nach einem Abbruch bekommt der Gast wieder die volle Zeit zur Rückkehr.
    fn extend(&mut self, now: Instant) {
        self.valid_until = now + CODE_VALID;
    }
}

fn random_code() -> Result<String, String> {
    // Bytes oberhalb des größten Vielfachen verwerfen, sonst wären manche
    // Zeichen häufiger.
    let limit = 256 - 256 % CODE_ALPHABET.len();
    let mut code = String::with_capacity(CODE_LEN);
    while code.len() < CODE_LEN {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes)
            .map_err(|e| format!("Es konnte kein sicherer Einladungscode erzeugt werden: {e}"))?;
        let usable = bytes.iter().map(|&b| b as usize).filter(|&b| b < limit);
        for b in usable.take(CODE_LEN - code.len()) {
            code.push(CODE_ALPHABET[b % CODE_ALPHABET.len()] as char);
        }
    }
    Ok(code)
}

/// Groß-/Kleinschreibung, Leerzeichen und Bindestriche sind beim Abtippen egal.
fn normalize_code(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Syntaxprüfung vor dem Verbindungsversuch; nur der echte Host bestätigt,
/// dass ein formal korrekter Code gültig ist. Keine Netzwerkaktion.
pub(crate) fn checked_code(code: &str) -> Result<String, String> {
    let normalized = normalize_code(code);
    if normalized.len() != CODE_LEN || !normalized.bytes().all(|c| CODE_ALPHABET.contains(&c)) {
        return Err(format!(
            "Der Einladungscode besteht aus {CODE_LEN} Zeichen (ohne 0/O, 1/I/L)."
        ));
    }
    Ok(normalized)
}
pub(crate) fn checked_address(address: &str) -> Result<(), String> {
    let url = websocket_url(address)?;
    url.as_str()
        .into_client_request()
        .map_err(|_| "Die Host-Adresse ist ungültig.".to_string())?;
    Ok(())
}
pub(crate) fn check_join_input(address: &str, code: &str) -> Result<String, String> {
    let code = checked_code(code)?;
    checked_address(address)?;
    Ok(code)
}
/// Laufzeit unabhängig davon, an welcher Stelle sich die Codes unterscheiden.
fn same_code(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let diff = a
        .iter()
        .zip(b)
        .fold(0u8, |acc, (x, y)| std::hint::black_box(acc | (x ^ y)));
    std::hint::black_box(diff) == 0
}

// ------------------------------------------------------------------- Socket

/// Zustand einer Verbindung, den auch andere Threads sehen.
struct Control {
    stop: Arc<AtomicBool>,
    start: Instant,
    /// Solange gesetzt, wartet der Socket bis zur Frist statt `WouldBlock` zu melden.
    deadline: Mutex<Option<Instant>>,
    /// Letzter Empfang in ms seit `start`.
    heard: AtomicU64,
    /// Bitte um einen sofortigen Ping.
    probe: AtomicBool,
    /// Der Platz geht an einen Nachfolger.
    kick: AtomicBool,
}

impl Control {
    fn new(stop: Arc<AtomicBool>, timeout: Duration) -> Arc<Control> {
        let now = Instant::now();
        Arc::new(Control {
            stop,
            start: now,
            deadline: Mutex::new(Some(now + timeout)),
            heard: AtomicU64::new(0),
            probe: AtomicBool::new(false),
            kick: AtomicBool::new(false),
        })
    }

    fn set_timeout(&self, timeout: Option<Duration>) {
        *lock(&self.deadline) = timeout.map(|t| Instant::now() + t);
    }

    fn mark_heard(&self) {
        self.heard
            .store(self.start.elapsed().as_millis() as u64, SeqCst);
    }

    fn last_heard(&self) -> Instant {
        self.start + Duration::from_millis(self.heard.load(SeqCst))
    }
}

/// Nicht blockierender TCP-Socket, der während des Verbindungsaufbaus bis zur
/// Frist wartet. So gelten Fristen auch innerhalb des TLS-Handshakes, und die
/// unter Windows unzuverlässigen Socket-Timeouts werden nicht gebraucht.
struct Socket {
    tcp: TcpStream,
    control: Arc<Control>,
}

impl Socket {
    fn new(tcp: TcpStream, control: Arc<Control>) -> io::Result<Socket> {
        tcp.set_nonblocking(true)?;
        tcp.set_nodelay(true)?;
        Ok(Socket { tcp, control })
    }

    fn retry<T>(&mut self, mut op: impl FnMut(&mut TcpStream) -> io::Result<T>) -> io::Result<T> {
        loop {
            match op(&mut self.tcp) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let Some(deadline) = *lock(&self.control.deadline) else {
                        return Err(e);
                    };
                    if self.control.stop.load(SeqCst) {
                        return Err(io::ErrorKind::ConnectionAborted.into());
                    }
                    if Instant::now() >= deadline {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    thread::sleep(IDLE_SLEEP);
                }
                other => return other,
            }
        }
    }
}

impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.retry(|tcp| tcp.read(buf))?;
        if n > 0 {
            self.control.mark_heard();
        }
        Ok(n)
    }
}

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.retry(|tcp| tcp.write(buf))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Vor der Codeprüfung nur winzige Nachrichten annehmen.
fn handshake_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(FRAGMENT)
        .write_buffer_size(FRAGMENT)
        .max_message_size(Some(1024))
        .max_frame_size(Some(1024))
}

fn allow_large_messages<S>(ws: &mut WebSocket<S>) {
    ws.set_config(|c| {
        c.max_message_size = Some(MAX_MESSAGE);
        c.max_frame_size = Some(MAX_MESSAGE);
    });
}

fn read_text<S: Read + Write>(ws: &mut WebSocket<S>) -> Result<String, WsError> {
    loop {
        match ws.read()? {
            Message::Text(text) => return Ok(text.as_str().to_owned()),
            Message::Ping(_) | Message::Pong(_) => {}
            _ => return Err(WsError::ConnectionClosed),
        }
    }
}

// --------------------------------------------------------------------- Host

struct HostShared {
    stop: Arc<AtomicBool>,
    workers: Arc<AtomicUsize>,
    state: Mutex<HostState>,
}

struct HostState {
    invite: Invite,
    guest: Option<Arc<Control>>,
}

fn listen(listener: TcpListener, shared: Arc<HostShared>, events: Sender<Internal>) {
    let pending = Arc::new(AtomicUsize::new(0));
    while !shared.stop.load(SeqCst) {
        let Ok((tcp, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(10));
            continue;
        };
        if pending.load(SeqCst) >= MAX_PENDING {
            continue;
        }
        let waiting = Worker::new(&pending);
        let worker = Worker::new(&shared.workers);
        let (shared, events) = (shared.clone(), events.clone());
        // Scheitert der Start, wird der Socket einfach wieder geschlossen.
        let _ = thread::Builder::new()
            .name("koop-verbindung".into())
            .spawn(move || {
                let _worker = worker;
                serve(tcp, &shared, &events, waiting);
            });
    }
}

fn serve(tcp: TcpStream, shared: &HostShared, events: &Sender<Internal>, waiting: Worker) {
    let control = Control::new(shared.stop.clone(), ACCEPT_TIMEOUT);
    let Ok(socket) = Socket::new(tcp, control.clone()) else {
        return;
    };
    // Fremde Anfragen auf die Tunneladresse sind kein Fehler des Spiels.
    let Ok(mut ws) = tungstenite::accept_with_config(socket, Some(handshake_config())) else {
        return;
    };
    let Ok(hello) = read_text(&mut ws) else {
        return;
    };
    let admitted = match hello.split_once(' ') {
        Some((HELLO, code)) => admit(shared, &control, &normalize_code(code), events),
        _ => Err("Der Host verwendet eine andere Spielversion.".to_owned()),
    };
    control.set_timeout(Some(Duration::from_secs(2)));
    if let Err(reason) = admitted {
        let _ = ws.send(Message::text(format!("nein {reason}")));
        // Auf das Auflegen des Gasts warten, sonst kann die Antwort verloren gehen.
        while ws.read().is_ok() {}
        return;
    }
    drop(waiting);

    if ws.send(Message::text("ok")).is_ok() {
        allow_large_messages(&mut ws);
        run_link(&mut ws, &control, events);
    }
    let mut state = lock(&shared.state);
    state.guest = None;
    state.invite.extend(Instant::now());
}

/// Prüft den Code und belegt den einen Gastplatz.
fn admit(
    shared: &HostShared,
    control: &Arc<Control>,
    code: &str,
    events: &Sender<Internal>,
) -> Result<(), String> {
    let arrived = Instant::now();
    loop {
        {
            let mut state = lock(&shared.state);
            let now = Instant::now();
            // Auch nach dem Warten auf den Platz erneut prüfen: Der Host kann
            // inzwischen einen neuen Code ausgestellt haben.
            let check = state.invite.check(code, now);
            match check {
                // Solange der Platz belegt ist, zählt auch ein abgelaufener Code:
                // Endet die Verbindung, gilt er ohnehin wieder.
                Check::Ok | Check::Expired if state.guest.is_some() => {
                    let guest = state.guest.as_ref().expect("eben geprüft");
                    if guest.last_heard() > arrived {
                        return Err("Es spielt bereits ein Gast mit. Der Platz ist belegt.".into());
                    }
                    // Vielleicht ist es derselbe Gast nach einem Abbruch, den der
                    // Host noch nicht bemerkt hat: nachfragen, bei Stille ablösen.
                    guest.probe.store(true, SeqCst);
                    if now - arrived > TAKEOVER_AFTER {
                        guest.kick.store(true, SeqCst);
                    }
                }
                Check::Ok => {
                    control.mark_heard();
                    state.guest = Some(control.clone());
                    return Ok(());
                }
                Check::Wait => {}
                Check::Wrong => return Err("Der Einladungscode ist falsch.".into()),
                Check::JustLocked => {
                    let _ = events.send(Internal::Error(
                        "Zu viele falsche Einladungscodes. Bitte einen neuen Code erstellen."
                            .into(),
                    ));
                    return Err("Der Einladungscode ist falsch.".into());
                }
                Check::Locked => {
                    return Err(
                        "Der Einladungscode ist gesperrt. Der Host muss einen neuen \
                                erstellen."
                            .into(),
                    );
                }
                Check::Expired => {
                    return Err(
                        "Der Einladungscode ist abgelaufen. Der Host muss einen neuen \
                                erstellen."
                            .into(),
                    );
                }
            }
        }
        if shared.stop.load(SeqCst) {
            return Err("Der Host hat die Sitzung beendet.".into());
        }
        if arrived.elapsed() > ACCEPT_TIMEOUT {
            return Err(
                "Gerade gibt es zu viele Beitrittsversuche. Bitte gleich noch einmal \
                        versuchen."
                    .into(),
            );
        }
        // Der Ping ist angefordert; nicht häufiger als nötig nachfragen.
        thread::sleep(Duration::from_millis(50));
    }
}

// --------------------------------------------------------------------- Gast

/// `Err`, solange keine Verbindung zustande kam. Danach meldet `run_link` das Ende.
fn run_guest(
    address: &str,
    code: &str,
    stop: Arc<AtomicBool>,
    events: &Sender<Internal>,
) -> Result<(), String> {
    if code.len() != CODE_LEN || !code.is_ascii() {
        return Err(format!("Der Einladungscode muss {CODE_LEN} Zeichen haben."));
    }
    let url = websocket_url(address)?;
    let request = url
        .as_str()
        .into_client_request()
        .map_err(|_| format!("Die Adresse „{address}“ ist ungültig."))?;
    let uri = request.uri();
    let host = uri
        .host()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .to_owned();
    let default_port = if uri.scheme_str() == Some("ws") {
        80
    } else {
        443
    };
    let port = uri.port_u16().unwrap_or(default_port);

    let control = Control::new(stop, JOIN_TIMEOUT);
    let tcp = connect_tcp(&host, port, &control)?;
    let socket = Socket::new(tcp, control.clone()).map_err(|e| describe(&e.into()))?;
    let connected =
        tungstenite::client_tls_with_config(request, socket, Some(handshake_config()), None);
    let (mut ws, _) = connected.map_err(|e| match e {
        HandshakeError::Failure(e) => describe(&e),
        HandshakeError::Interrupted(_) => "Der Host antwortet nicht.".to_owned(),
    })?;

    control.set_timeout(Some(JOIN_TIMEOUT));
    ws.send(Message::text(format!("{HELLO} {code}")))
        .map_err(|e| describe(&e))?;
    let answer = read_text(&mut ws).map_err(|e| describe(&e))?;
    if answer != "ok" {
        let _ = ws.close(None);
        return Err(match answer.strip_prefix("nein ") {
            Some(reason) => reason.to_owned(),
            None => "Unter dieser Adresse läuft kein passendes Eisplanet-Spiel.".to_owned(),
        });
    }
    allow_large_messages(&mut ws);
    run_link(&mut ws, &control, events);
    Ok(())
}

fn connect_tcp(host: &str, port: u16, control: &Control) -> Result<TcpStream, String> {
    let unreachable = || format!("„{host}“ wurde nicht gefunden. Stimmt die Adresse?");
    let mut addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|_| unreachable())?
        .collect();
    if addrs.is_empty() {
        return Err(unreachable());
    }
    // Der Host lauscht nur auf IPv4. Bei `localhost` spart das den Umweg über ::1.
    addrs.sort_by_key(|a| !a.is_ipv4());
    let deadline = control.start + JOIN_TIMEOUT;
    let mut last = None;
    for addr in addrs {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || control.stop.load(SeqCst) {
            break;
        }
        match TcpStream::connect_timeout(&addr, left.min(Duration::from_secs(6))) {
            Ok(tcp) => return Ok(tcp),
            Err(e) => last = Some(e),
        }
    }
    Err(match last {
        Some(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
            format!("Unter {host}:{port} nimmt niemand Verbindungen an. Läuft der Host schon?")
        }
        _ => format!("{host}:{port} ist nicht erreichbar."),
    })
}

fn websocket_url(address: &str) -> Result<String, String> {
    let address = address.trim();
    if address.is_empty() {
        return Err("Bitte die Adresse des Hosts eingeben.".into());
    }
    let Some((scheme, rest)) = address.split_once("://") else {
        let authority = address.split('/').next().unwrap_or_default();
        let host = authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host);
        let local = host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost");
        return Ok(format!("{}://{address}", if local { "ws" } else { "wss" }));
    };
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => "wss",
        "http" | "ws" => "ws",
        other => {
            return Err(format!(
                "Adressen mit „{other}://“ werden nicht unterstützt."
            ));
        }
    };
    Ok(format!("{scheme}://{rest}"))
}

/// Verständlicher Text für Fehler beim Verbinden und im Betrieb.
fn describe(error: &WsError) -> String {
    match error {
        WsError::Io(e) if e.kind() == io::ErrorKind::TimedOut => {
            "Der Host hat nicht rechtzeitig geantwortet.".into()
        }
        WsError::Tls(TlsError::Native(e)) => format!(
            "Die sichere Verbindung wurde abgelehnt, etwa wegen eines ungültigen Zertifikats: {e}"
        ),
        WsError::Tls(e) => format!("Die sichere Verbindung ist fehlgeschlagen: {e}"),
        WsError::Http(response) => match response.status().as_u16() {
            code @ (502..=504 | 520..=530) => format!(
                "Der Tunnel ist erreichbar, der Host dahinter nicht (HTTP {code}). Läuft das \
                 Spiel beim Host noch?"
            ),
            code => format!("Unter dieser Adresse läuft kein Eisplanet-Host (HTTP {code})."),
        },
        WsError::Capacity(_) => "Die Gegenseite hat eine zu große Nachricht geschickt.".into(),
        WsError::Io(_)
        | WsError::ConnectionClosed
        | WsError::AlreadyClosed
        | WsError::Protocol(tungstenite::error::ProtocolError::ResetWithoutClosingHandshake) => {
            "Die Verbindung wurde unterbrochen.".into()
        }
        other => format!("Die Verbindung ist gestört: {other}"),
    }
}

// --------------------------------------------------------- Laufende Verbindung

/// Verbindung aus Sicht von `Transport`.
struct Link {
    queue: Sender<Vec<u8>>,
    outgoing: Load,
    incoming: Load,
    overflow: AtomicBool,
}

/// Füllstand einer Warteschlange.
#[derive(Default)]
struct Load {
    messages: AtomicUsize,
    bytes: AtomicUsize,
}

impl Load {
    /// `false`, wenn die Grenze überschritten ist.
    fn add(&self, bytes: usize) -> bool {
        let messages = self.messages.fetch_add(1, SeqCst) + 1;
        let bytes = self.bytes.fetch_add(bytes, SeqCst) + bytes;
        messages <= QUEUE_MESSAGES && bytes <= QUEUE_BYTES
    }

    fn remove(&self, bytes: usize) {
        self.messages.fetch_sub(1, SeqCst);
        self.bytes.fetch_sub(bytes, SeqCst);
    }
}

/// Wie eine Verbindung endet.
enum End {
    /// Die Gegenseite ist weg oder hat sich verabschiedet.
    Remote(String),
    /// Wir trennen: eigener Grund und Text für die Gegenseite.
    Local(String, &'static str),
}

/// Meldet `Connected`, bedient die Verbindung bis zum Ende und meldet `Disconnected`.
fn run_link<S: Read + Write>(ws: &mut WebSocket<S>, control: &Control, events: &Sender<Internal>) {
    control.set_timeout(None);
    control.mark_heard();
    let (queue, outbox) = mpsc::channel();
    let link = Arc::new(Link {
        queue,
        outgoing: Load::default(),
        incoming: Load::default(),
        overflow: AtomicBool::new(false),
    });
    if events.send(Internal::Connected(link.clone())).is_err() {
        return;
    }
    let mut pump = Pump {
        ws,
        control,
        link: &link,
        outbox,
        current: None,
        blocked_since: None,
        last_ping: Instant::now(),
    };
    let end = loop {
        match pump.step(events) {
            Ok(true) => {}
            Ok(false) => thread::sleep(IDLE_SLEEP),
            Err(end) => break end,
        }
    };
    let reason = match end {
        End::Remote(reason) => reason,
        End::Local(reason, farewell) => {
            // Zuerst melden: Das Spiel soll nicht auf die Verabschiedung warten.
            let _ = events.send(Internal::Disconnected(reason));
            say_goodbye(ws, farewell);
            return;
        }
    };
    let _ = events.send(Internal::Disconnected(reason));
}

/// Schickt den Grund mit und wartet kurz auf die Bestätigung.
fn say_goodbye<S: Read + Write>(ws: &mut WebSocket<S>, text: &str) {
    let frame = CloseFrame {
        code: CloseCode::Away,
        reason: text.into(),
    };
    let _ = ws.close(Some(frame));
    let deadline = Instant::now() + Duration::from_millis(200);
    while Instant::now() < deadline {
        match ws.read() {
            Ok(_) => {}
            Err(e) if would_block(&e) => thread::sleep(IDLE_SLEEP),
            Err(_) => break,
        }
    }
}

fn would_block(error: &WsError) -> bool {
    matches!(error, WsError::Io(e) if e.kind() == io::ErrorKind::WouldBlock)
}

struct Pump<'a, S> {
    ws: &'a mut WebSocket<S>,
    control: &'a Control,
    link: &'a Link,
    outbox: Receiver<Vec<u8>>,
    /// Angefangene Nachricht und wie viel davon schon übergeben ist.
    current: Option<(Vec<u8>, usize)>,
    /// Gesetzt, solange tungstenite noch ungeschriebene Bytes hält.
    blocked_since: Option<Instant>,
    last_ping: Instant,
}

impl<S: Read + Write> Pump<'_, S> {
    /// Ein Durchlauf ohne Warten. `true`, wenn es etwas zu tun gab.
    fn step(&mut self, events: &Sender<Internal>) -> Result<bool, End> {
        if self.control.stop.load(SeqCst) {
            return Err(End::Local(
                String::new(),
                "Die Gegenseite hat die Sitzung beendet.",
            ));
        }
        if self.control.kick.load(SeqCst) {
            return Err(End::Local(
                "Der Gast war nicht mehr erreichbar und verbindet sich neu.".into(),
                "Die Verbindung wurde durch eine neue ersetzt.",
            ));
        }
        if self.link.overflow.load(SeqCst) {
            return Err(End::Local(
                "Die Verbindung ist zu langsam, es haben sich zu viele Daten angestaut.".into(),
                "Die Verbindung ist zu langsam und wurde getrennt.",
            ));
        }
        let received = self.receive(events)?;
        let sent = self.transmit()?;

        let now = Instant::now();
        let silent = now.saturating_duration_since(self.control.last_heard()) > DEAD_AFTER;
        let stuck = self
            .blocked_since
            .is_some_and(|since| now - since > DEAD_AFTER);
        if silent || stuck {
            return Err(End::Local(
                format!(
                    "Die Gegenseite antwortet seit {} Sekunden nicht.",
                    DEAD_AFTER.as_secs()
                ),
                "Die Verbindung hat zu lange nicht geantwortet.",
            ));
        }
        Ok(received || sent)
    }

    fn receive(&mut self, events: &Sender<Internal>) -> Result<bool, End> {
        let mut busy = false;
        // Begrenzt, damit bei Dauerempfang auch gesendet wird.
        for _ in 0..64 {
            match self.ws.read() {
                Ok(Message::Binary(data)) => {
                    if !self.link.incoming.add(data.len()) {
                        return Err(End::Local(
                            "Das Spiel kam mit den empfangenen Daten nicht hinterher.".into(),
                            "Die Gegenseite kam mit den Daten nicht hinterher.",
                        ));
                    }
                    let _ = events.send(Internal::Message(data.into()));
                }
                Ok(Message::Close(frame)) => {
                    // Die Bestätigung hat tungstenite schon vorbereitet.
                    let _ = self.ws.flush();
                    let reason = frame
                        .map(|f| f.reason.as_str().to_owned())
                        .unwrap_or_default();
                    return Err(End::Remote(if reason.is_empty() {
                        "Die Gegenseite hat die Verbindung beendet.".into()
                    } else {
                        reason
                    }));
                }
                Ok(_) => {}
                Err(e) if would_block(&e) => break,
                Err(e) => return Err(End::Remote(describe(&e))),
            }
            busy = true;
        }
        Ok(busy)
    }

    fn transmit(&mut self) -> Result<bool, End> {
        if self.blocked_since.is_some() {
            let flushed = self.ws.flush();
            self.track(flushed)?;
            if self.blocked_since.is_some() {
                return Ok(false);
            }
        }
        let mut written = 0;
        let mut busy = false;
        if self.control.probe.swap(false, SeqCst) || self.last_ping.elapsed() >= PING_EVERY {
            self.last_ping = Instant::now();
            self.write(Message::Ping(Vec::new().into()))?;
            busy = true;
        }
        while self.blocked_since.is_none() && written < WRITE_BUDGET {
            let Some((data, offset)) = self
                .current
                .take()
                .or_else(|| self.outbox.try_recv().ok().map(|data| (data, 0)))
            else {
                break;
            };
            // In Stücken: So passt ein Ping dazwischen, und tungstenite muss beim
            // teilweisen Schreiben keinen riesigen Puffer umkopieren.
            let end = data.len().min(offset + FRAGMENT);
            let kind = if offset == 0 {
                Data::Binary
            } else {
                Data::Continue
            };
            let last = end == data.len();
            let frame = Frame::message(data[offset..end].to_vec(), OpCode::Data(kind), last);
            written += end - offset;
            busy = true;
            if last {
                self.link.outgoing.remove(data.len());
            } else {
                self.current = Some((data, end));
            }
            self.write(Message::Frame(frame))?;
        }
        if busy && self.blocked_since.is_none() {
            let flushed = self.ws.flush();
            self.track(flushed)?;
        }
        Ok(busy)
    }

    fn write(&mut self, message: Message) -> Result<(), End> {
        let result = self.ws.write(message);
        self.track(result)
    }

    /// Bei `WouldBlock` liegt der Frame bereits im Puffer von tungstenite und wird
    /// beim nächsten `flush` fertig geschrieben, darf also nicht erneut übergeben werden.
    fn track(&mut self, result: Result<(), WsError>) -> Result<(), End> {
        match result {
            Ok(()) => {
                self.blocked_since = None;
                Ok(())
            }
            Err(e) if would_block(&e) => {
                self.blocked_since.get_or_insert_with(Instant::now);
                Ok(())
            }
            Err(e) => Err(End::Remote(describe(&e))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sammelt Ereignisse, bis eines passt; liefert alle bis dahin.
    fn wait_for(t: &mut Transport, want: impl Fn(&TransportEvent) -> bool) -> Vec<TransportEvent> {
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            seen.extend(t.poll());
            if seen.iter().any(&want) {
                return seen;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("Ereignis blieb aus, gesehen: {} Stück", seen.len());
    }

    fn connected(e: &TransportEvent) -> bool {
        matches!(e, TransportEvent::Connected)
    }

    fn message(t: &mut Transport) -> Vec<u8> {
        wait_for(t, |e| matches!(e, TransportEvent::Message(_)))
            .into_iter()
            .find_map(|e| {
                if let TransportEvent::Message(m) = e {
                    Some(m)
                } else {
                    None
                }
            })
            .unwrap()
    }

    fn error(t: &mut Transport) -> String {
        wait_for(t, |e| matches!(e, TransportEvent::Error(_)))
            .into_iter()
            .find_map(|e| {
                if let TransportEvent::Error(text) = e {
                    Some(text)
                } else {
                    None
                }
            })
            .unwrap()
    }

    fn disconnected(t: &mut Transport) -> String {
        wait_for(t, |e| matches!(e, TransportEvent::Disconnected { .. }))
            .into_iter()
            .find_map(|e| match e {
                TransportEvent::Disconnected { reason } => Some(reason),
                _ => None,
            })
            .unwrap()
    }

    fn address(host: &Transport) -> String {
        format!("127.0.0.1:{}", host.local_port().unwrap())
    }

    fn pair() -> (Transport, Transport) {
        let mut host = Transport::host(0).unwrap();
        let mut guest = Transport::join(&address(&host), &host.invite_code().unwrap());
        wait_for(&mut host, connected);
        wait_for(&mut guest, connected);
        (host, guest)
    }

    #[test]
    fn sends_both_ways_and_frees_port() {
        fn send_sync<T: Send + Sync + 'static>() {}
        send_sync::<Transport>();
        let (mut host, mut guest) = pair();
        assert!(host.is_host() && !guest.is_host());
        assert!(host.is_connected() && guest.is_connected());
        host.send(b"vom Host".to_vec());
        guest.send(b"vom Gast".to_vec());
        assert_eq!(message(&mut guest), b"vom Host");
        assert_eq!(message(&mut host), b"vom Gast");
        host.send(Vec::new());
        assert_eq!(message(&mut guest), b"");

        let port = host.local_port().unwrap();
        host.close();
        assert_eq!(
            disconnected(&mut guest),
            "Die Gegenseite hat die Sitzung beendet."
        );
        assert!(!guest.is_connected());
        Transport::host(port).unwrap();
    }

    #[test]
    fn rejects_wrong_replaced_and_malformed_codes() {
        let mut host = Transport::host(0).unwrap();
        let old = host.invite_code().unwrap();
        let new = host.new_invite();
        assert_ne!(old, new);
        assert!(error(&mut Transport::join(&address(&host), &old)).contains("falsch"));
        assert!(error(&mut Transport::join(&address(&host), "abc")).contains("8 Zeichen"));
        // Tippweise des Gasts ist egal; nach dem Fehlversuch greift kurz die Wartezeit.
        let typed = format!(" {}-{} ", &new[..4].to_lowercase(), &new[4..]);
        wait_for(&mut Transport::join(&address(&host), &typed), connected);
    }

    #[test]
    fn rejects_second_guest() {
        let (mut host, mut guest) = pair();
        let code = host.invite_code().unwrap();
        assert!(error(&mut Transport::join(&address(&host), &code)).contains("belegt"));
        guest.send(vec![7]);
        assert_eq!(message(&mut host), [7]);
        assert!(guest.is_connected() && guest.poll().is_empty());
    }

    #[test]
    fn reconnects_with_same_code() {
        let (mut host, guest) = pair();
        let code = host.invite_code().unwrap();
        drop(guest);
        disconnected(&mut host);
        assert!(!host.is_connected());
        host.send(vec![1]); // verfällt
        let mut guest = Transport::join(&address(&host), &code);
        wait_for(&mut host, connected);
        host.send(vec![2]);
        assert_eq!(message(&mut guest), [2]);
    }

    /// Alte Verbindung hängt ohne Abmeldung: Der Rückkehrer löst sie ab.
    #[test]
    fn replaces_silent_guest() {
        let mut host = Transport::host(0).unwrap();
        let code = host.invite_code().unwrap();
        let (mut silent, _) = tungstenite::connect(format!("ws://{}", address(&host))).unwrap();
        silent
            .send(Message::text(format!("{HELLO} {code}")))
            .unwrap();
        wait_for(&mut host, connected);
        let mut guest = Transport::join(&address(&host), &code);
        wait_for(&mut guest, connected);
        disconnected(&mut host);
        if !host.is_connected() {
            wait_for(&mut host, connected);
        }
        guest.send(vec![3]);
        assert_eq!(message(&mut host), [3]);
    }

    #[test]
    fn carries_large_messages_intact_and_in_order() {
        let (mut host, mut guest) = pair();
        let big: Vec<u8> = (0..5_000_000u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
            .collect();
        host.send(big.clone());
        host.send(vec![9]);
        guest.send(big.clone());
        assert!(message(&mut host) == big);
        let mut got = Vec::new();
        while got.len() < 2 {
            got.extend(guest.poll());
            thread::sleep(Duration::from_millis(1));
        }
        assert!(
            got == [
                TransportEvent::Message(big),
                TransportEvent::Message(vec![9])
            ]
        );
    }

    #[test]
    fn slow_guest_is_dropped() {
        let mut host = Transport::host(0).unwrap();
        let code = host.invite_code().unwrap();
        // Liest nach dem Code nie wieder.
        let (mut stuck, _) = tungstenite::connect(format!("ws://{}", address(&host))).unwrap();
        stuck
            .send(Message::text(format!("{HELLO} {code}")))
            .unwrap();
        wait_for(&mut host, connected);
        for _ in 0..5 {
            host.send(vec![0; MAX_MESSAGE / 2]);
        }
        assert!(disconnected(&mut host).contains("zu langsam"));
    }

    #[test]
    fn invite_expires_extends_and_locks() {
        let start = Instant::now();
        let mut invite = Invite::new(Some("ABCDEFGH".into()), start);
        assert_eq!(invite.check("ABCDEFGH", start), Check::Ok);
        let later = start + CODE_VALID;
        assert_eq!(invite.check("ABCDEFGH", later), Check::Expired);
        invite.extend(later);
        assert_eq!(invite.check("ABCDEFGH", later), Check::Ok);
        assert_eq!(invite.check("ABCDEFGX", later), Check::Wrong);
        assert_eq!(invite.check("ABCDEFGH", later), Check::Wait);
        for i in 1..MAX_FAILS {
            let now = later + MAX_FAIL_DELAY * i;
            let expected = if i + 1 == MAX_FAILS {
                Check::JustLocked
            } else {
                Check::Wrong
            };
            assert_eq!(invite.check("XXXXXXXX", now), expected);
        }
        let end = later + MAX_FAIL_DELAY * MAX_FAILS;
        assert_eq!(invite.check("ABCDEFGH", end), Check::Locked);
    }

    #[test]
    fn maps_addresses() {
        for (input, url) in [
            (" https://a.trycloudflare.com ", "wss://a.trycloudflare.com"),
            ("http://a.de/x", "ws://a.de/x"),
            ("wss://a.de", "wss://a.de"),
            ("ws://a.de:5", "ws://a.de:5"),
            ("127.0.0.1:7777", "ws://127.0.0.1:7777"),
            ("localhost:7777", "ws://localhost:7777"),
            ("127.0.0.1.example.com", "wss://127.0.0.1.example.com"),
            ("a.trycloudflare.com", "wss://a.trycloudflare.com"),
        ] {
            assert_eq!(websocket_url(input).unwrap(), url);
        }
        assert!(websocket_url("ftp://a.de").is_err());
        assert!(websocket_url("  ").is_err());
    }

    /// Braucht Internet: gültiges Zertifikat kommt bis zur HTTP-Antwort, ein
    /// abgelaufenes wird abgelehnt.
    #[test]
    #[ignore]
    fn checks_certificates() {
        let valid = error(&mut Transport::join("https://example.com", "AAAAAAAA"));
        assert!(valid.contains("HTTP"), "{valid}");
        let expired = error(&mut Transport::join(
            "https://expired.badssl.com",
            "AAAAAAAA",
        ));
        assert!(expired.contains("Zertifikat"), "{expired}");
    }
}
