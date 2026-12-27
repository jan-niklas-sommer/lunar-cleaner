//! Explicit E191 two-process review. Only installed with its isolated review
//! flag; no production network/menu/storage state is manufactured here.
//! Native keyboard events drive real WidgetKey/Focus/Activate handlers.
use super::build_id;
use crate::{
    economy::ledger::Ledger,
    input::InputMode,
    menu::widgets::WidgetKey,
    net::sync::{HostInfo, NetRequest, NetRequests, NetStatus},
    planet::ice::IceWorld,
    preferences::{LocalLanguage, Preferences},
    session::{GameState, LocalPlayer, Players, Role, RoundInfo, SnapshotEpoch, types::PlayerId},
    test_world::{self, Mode},
};
use bevy::{
    camera::RenderTarget,
    ecs::system::{SystemParam, SystemState},
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    text::{EditableText, TextLayoutInfo},
    ui::{
        CalculatedClip, ComputedNode, ComputedUiRenderTargetInfo, ComputedUiTargetCamera,
        InteractionDisabled, UiGlobalTransform,
    },
    ui_widgets::Button,
    window::{PrimaryWindow, WindowRef},
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const FLAG: &str = "EISPLANET_E191_REVIEW_PAIR";
const MARKER: &str = "EISPLANET-E191-PAIR-REVIEW-V1";
const SIZE: (u32, u32) = (1280, 720); // existing production Cozy controls verified at this size
const INVITE: &str = "invite.private";
const MAX_CONNECTIONS: u32 = 3;
const MAX_ATTEMPTS: u8 = 5;
const INIT_PREFS: &[u8] = b"master = 0.0";
const TIME_LIMIT: Duration = Duration::from_secs(180);
const STEP_LIMIT: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Peer {
    Host,
    Guest,
}
impl Peer {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "host" => Some(Self::Host),
            "guest" => Some(Self::Guest),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Guest => "guest",
        }
    }
    fn role(self) -> Role {
        match self {
            Self::Host => Role::Host,
            Self::Guest => Role::Guest,
        }
    }
    fn expected_captures(self) -> u8 {
        match self {
            Self::Host => 1,
            Self::Guest => 6,
        }
    }
}
fn absent(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}
fn plain(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !meta.file_type().is_symlink()
}
fn local_folder(p: &Path) -> bool {
    if !p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::CurDir | std::path::Component::ParentDir
            )
        })
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(p.components().next(),Some(Component::Prefix(x)) if matches!(x.kind(),Prefix::Disk(_)))
        {
            return false;
        }
    }
    p.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && plain(&m)))
}
fn regular(p: &Path) -> bool {
    p.parent().is_some_and(local_folder)
        && fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && plain(&m))
}
fn read_small(p: &Path, max: usize) -> Option<Vec<u8>> {
    if !regular(p) {
        return None;
    }
    let f = fs::File::open(p).ok()?;
    if f.metadata().ok()?.len() > max as u64 {
        return None;
    }
    let mut out = Vec::new();
    f.take(max as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() <= max).then_some(out)
}
fn create_file(p: &Path, bytes: &[u8]) -> Result<(), &'static str> {
    if !p.parent().is_some_and(local_folder) || !absent(p) {
        return Err("review output must be fresh in the checked local folder");
    }
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(p)
        .map_err(|_| "review output create failed")?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|_| "review output write failed")
}
fn signal(dir: &Path, name: &str) -> Result<(), &'static str> {
    create_file(&dir.join(name), b"E191_PAIR_OK\n")
}
fn signaled(dir: &Path, name: &str) -> bool {
    read_small(&dir.join(name), 64).as_deref() == Some(b"E191_PAIR_OK\n")
}

/// The only private rendezvous data. Never print/debug it, never capture an
/// invitation/entry UI and never accept a non-loopback or caller path.
#[derive(Clone)]
struct Invite {
    port: u16,
    code: String,
    seed: u64,
    wallet_bits: u64,
}
impl Invite {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let s = std::str::from_utf8(bytes).ok()?;
        let mut lines = s.lines();
        if lines.next()? != "E191PAIR/1" {
            return None;
        }
        let port = lines.next()?.strip_prefix("port=")?.parse::<u16>().ok()?;
        let code = lines.next()?.strip_prefix("code=")?;
        let seed = lines.next()?.strip_prefix("seed=")?.parse::<u64>().ok()?;
        let wallet_bits = lines.next()?.strip_prefix("wallet=")?.parse::<u64>().ok()?;
        if lines.next().is_some()
            || port == 0
            || code.len() != 8
            || !code
                .bytes()
                .all(|x| b"23456789ABCDEFGHJKMNPQRSTUVWXYZ".contains(&x))
            || !f64::from_bits(wallet_bits).is_finite()
        {
            return None;
        }
        Some(Self {
            port,
            code: code.into(),
            seed,
            wallet_bits,
        })
    }
    fn publish(&self, dir: &Path) -> Result<(), &'static str> {
        let text = format!(
            "E191PAIR/1\nport={}\ncode={}\nseed={}\nwallet={}\n",
            self.port, self.code, self.seed, self.wallet_bits
        );
        if Self::parse(text.as_bytes()).is_none() {
            return Err("invalid actual HostInfo rendezvous");
        }
        let temp = dir.join("invite.pending");
        let path = dir.join(INVITE);
        create_file(&temp, text.as_bytes())?;
        if !absent(&path) {
            return Err("invitation destination already exists");
        }
        fs::rename(temp, path).map_err(|_| "private invitation publication failed")
    }
}

// A bounded, byte-transparent LOCAL fault injector only. The real game
// authenticates through actual TCP/WebSocket on both ends. No public socket,
// no protocol data inspection, no process termination or NetStatus mutation.
struct Relay {
    port: u16,
    stop: Arc<AtomicBool>,
    cut: Arc<AtomicU32>,
    accepted: Arc<AtomicU32>,
    closed: Arc<AtomicU32>,
    failed: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
struct Pipe {
    data: Box<[u8; 32 << 10]>,
    from: usize,
    to: usize,
}
impl Default for Pipe {
    fn default() -> Self {
        Self {
            data: Box::new([0; 32 << 10]),
            from: 0,
            to: 0,
        }
    }
}
impl Pipe {
    fn pump(&mut self, src: &mut TcpStream, dst: &mut TcpStream) -> io::Result<bool> {
        if self.from == self.to {
            self.from = 0;
            self.to = 0;
            match src.read(&mut self.data[..]) {
                Ok(0) => return Ok(false),
                Ok(n) => self.to = n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        if self.from < self.to {
            match dst.write(&self.data[self.from..self.to]) {
                Ok(0) => return Ok(false),
                Ok(n) => self.from += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    }
}
impl Relay {
    fn start(host_port: u16) -> Result<Self, &'static str> {
        if host_port == 0 {
            return Err("invalid local host port");
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|_| "loopback fault listener failed")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "loopback listener setup failed")?;
        let port = listener
            .local_addr()
            .map_err(|_| "loopback listener address failed")?
            .port();
        let stop = Arc::new(AtomicBool::new(false));
        let cut = Arc::new(AtomicU32::new(0));
        let accepted = Arc::new(AtomicU32::new(0));
        let closed = Arc::new(AtomicU32::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let (s, c, a, d, f) = (
            stop.clone(),
            cut.clone(),
            accepted.clone(),
            closed.clone(),
            failed.clone(),
        );
        let worker = thread::Builder::new()
            .name("e191-local-pair-fault".into())
            .spawn(move || {
                let dest = SocketAddrV4::new(Ipv4Addr::LOCALHOST, host_port).into();
                while !s.load(Ordering::Acquire) && a.load(Ordering::Acquire) < MAX_CONNECTIONS {
                    let (mut client, source) = match listener.accept() {
                        Ok(pair) => pair,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                            continue;
                        }
                        Err(_) => {
                            f.store(true, Ordering::Release);
                            break;
                        }
                    };
                    if !source.ip().is_loopback() {
                        let _ = client.shutdown(Shutdown::Both);
                        f.store(true, Ordering::Release);
                        break;
                    }
                    let mut server = match TcpStream::connect_timeout(&dest, Duration::from_secs(1))
                    {
                        Ok(x) => x,
                        Err(_) => {
                            f.store(true, Ordering::Release);
                            break;
                        }
                    };
                    if client
                        .set_nonblocking(true)
                        .and_then(|_| server.set_nonblocking(true))
                        .is_err()
                    {
                        f.store(true, Ordering::Release);
                        break;
                    }
                    let generation = a.fetch_add(1, Ordering::AcqRel) + 1;
                    let (mut up, mut down) = (Pipe::default(), Pipe::default());
                    while !s.load(Ordering::Acquire) && c.load(Ordering::Acquire) < generation {
                        if !up.pump(&mut client, &mut server).unwrap_or(false)
                            || !down.pump(&mut server, &mut client).unwrap_or(false)
                        {
                            break;
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                    let _ = client.shutdown(Shutdown::Both);
                    let _ = server.shutdown(Shutdown::Both);
                    d.store(generation, Ordering::Release);
                    // An unscheduled closure before the requested loss is not a
                    // successful test event. The real status still reports it.
                    if !s.load(Ordering::Acquire)
                        && c.load(Ordering::Acquire) < generation
                        && generation < MAX_CONNECTIONS
                    {
                        f.store(true, Ordering::Release);
                        break;
                    }
                }
            })
            .map_err(|_| "local fault worker start failed")?;
        Ok(Self {
            port,
            stop,
            cut,
            accepted,
            closed,
            failed,
            worker: Some(worker),
        })
    }
    fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }
    fn cut(&self, n: u32) -> Result<(), &'static str> {
        if n == 0
            || n > 2
            || self.accepted.load(Ordering::Acquire) != n
            || self.cut.load(Ordering::Acquire) != n - 1
        {
            return Err("incorrect local fault generation");
        }
        self.cut.store(n, Ordering::Release);
        Ok(())
    }
    fn healthy(&self) -> bool {
        !self.failed.load(Ordering::Acquire)
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Offline,
    Waiting,
    Connecting,
    Connected,
    Lost,
}
fn link(s: &NetStatus) -> Link {
    match s {
        NetStatus::Offline => Link::Offline,
        NetStatus::Waiting => Link::Waiting,
        NetStatus::Connecting => Link::Connecting,
        NetStatus::Connected => Link::Connected,
        NetStatus::Lost(_) => Link::Lost,
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Semantic {
    role: Role,
    game: GameState,
    mode: InputMode,
    link: Link,
    epoch: u64,
    prefs: Preferences,
}
fn semantic(world: &World) -> Semantic {
    Semantic {
        role: *world.resource::<Role>(),
        game: *world.resource::<State<GameState>>().get(),
        mode: *world.resource::<InputMode>(),
        link: link(world.resource::<NetStatus>()),
        epoch: world.resource::<SnapshotEpoch>().0,
        prefs: world.resource::<Preferences>().clone(),
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rect {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}
impl Rect {
    fn contains(&self, p: Vec2) -> bool {
        p.is_finite()
            && p.x >= self.left as f32
            && p.x < self.right as f32
            && p.y >= self.top as f32
            && p.y < self.bottom as f32
    }
}
fn screen() -> Rect {
    Rect {
        left: 0,
        top: 0,
        right: SIZE.0 as usize,
        bottom: SIZE.1 as usize,
    }
}
#[derive(Clone)]
struct Label {
    text: &'static str,
    key: Option<&'static str>,
}
const HUD: &[Label] = &[
    Label {
        text: "TEAMKASSE",
        key: None,
    },
    Label {
        text: "PLANET / FREIGELEGT",
        key: None,
    },
];
const PAUSE_DE: &[Label] = &[
    Label {
        text: "Pause",
        key: None,
    },
    Label {
        text: "Mit dem Host verbunden",
        key: None,
    },
    Label {
        text: "Weiter",
        key: Some("menu:Resume"),
    },
    Label {
        text: "Einstellungen",
        key: Some("menu:Options"),
    },
];
const SETTINGS_EN: &[Label] = &[
    Label {
        text: "Settings",
        key: None,
    },
    Label {
        text: "Language",
        key: None,
    },
    Label {
        text: "English",
        key: None,
    },
    Label {
        text: "Cancel",
        key: Some("menu:Back"),
    },
    Label {
        text: "Apply",
        key: Some("menu:ApplyOptions"),
    },
];
const APPLIED_EN: &[Label] = &[
    Label {
        text: "Pause",
        key: None,
    },
    Label {
        text: "Connected to host",
        key: None,
    },
    Label {
        text: "Settings saved.",
        key: None,
    },
    Label {
        text: "Resume",
        key: Some("menu:Resume"),
    },
];
const PAUSE_EN: &[Label] = &[
    Label {
        text: "Pause",
        key: None,
    },
    Label {
        text: "Connected to host",
        key: None,
    },
    Label {
        text: "Resume",
        key: Some("menu:Resume"),
    },
    Label {
        text: "Settings",
        key: Some("menu:Options"),
    },
];
#[derive(Clone, Debug, PartialEq)]
struct Witness {
    state: Semantic,
    camera: Entity,
    anchors: Vec<(Entity, Rect)>,
}
#[derive(SystemParam)]
struct Probe<'w, 's> {
    texts: Query<
        'w,
        's,
        (
            Entity,
            &'static Text,
            &'static TextColor,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
            &'static ComputedUiTargetCamera,
            &'static ComputedUiRenderTargetInfo,
            &'static TextLayoutInfo,
            Option<&'static CalculatedClip>,
        ),
    >,
    cameras: Query<'w, 's, (&'static Camera, &'static RenderTarget)>,
    primary: Query<'w, 's, Entity, With<PrimaryWindow>>,
    parents: Query<'w, 's, &'static ChildOf>,
    buttons: Query<'w, 's, (&'static WidgetKey, Has<InteractionDisabled>), With<Button>>,
    fields: Query<
        'w,
        's,
        (
            &'static WidgetKey,
            &'static InheritedVisibility,
            &'static ComputedNode,
        ),
        With<EditableText>,
    >,
    role: Res<'w, Role>,
    game: Res<'w, State<GameState>>,
    mode: Res<'w, InputMode>,
    status: Res<'w, NetStatus>,
    epoch: Res<'w, SnapshotEpoch>,
    prefs: Res<'w, Preferences>,
}
impl Probe<'_, '_> {
    fn state(&self) -> Semantic {
        Semantic {
            role: *self.role,
            game: *self.game.get(),
            mode: *self.mode,
            link: link(&self.status),
            epoch: self.epoch.0,
            prefs: self.prefs.clone(),
        }
    }
    fn owner(&self, mut entity: Entity, key: &str) -> bool {
        for _ in 0..16 {
            if let Ok((actual, disabled)) = self.buttons.get(entity) {
                return !disabled && actual.0 == key;
            }
            let Ok(parent) = self.parents.get(entity) else {
                return false;
            };
            entity = parent.parent();
        }
        false
    }
    fn witness(&self, labels: &[Label], secret: &str) -> Option<Witness> {
        let primary = self.primary.single().ok()?;
        if self.fields.iter().any(|(key, visible, node)| {
            visible.get()
                && !node.is_empty()
                && matches!(
                    key.0.as_str(),
                    "field:Address" | "field:Code" | "field:Port"
                )
        }) {
            return None;
        }
        let mut slots = vec![Vec::<(Entity, Entity, Rect)>::new(); labels.len()];
        for (entity, text, color, node, transform, visible, target, info, layout, clip) in
            &self.texts
        {
            if !visible.get()
                || node.is_empty()
                || color.0.alpha() <= 0.1
                || layout.glyphs.is_empty()
                || info.physical_size() != UVec2::new(SIZE.0, SIZE.1)
            {
                continue;
            }
            let Some(camera) = target.get() else { continue };
            let Ok((cam, rt)) = self.cameras.get(camera) else {
                continue;
            };
            if !cam.is_active
                || cam.viewport.is_some()
                || !(matches!(rt, RenderTarget::Window(WindowRef::Primary))
                    || matches!(rt,RenderTarget::Window(WindowRef::Entity(e)) if *e==primary))
            {
                continue;
            }
            // Never save any invitation/endpoint text, even from this synthetic
            // private round. Join form/host invitation screens aren't captures.
            if (!secret.is_empty() && text.0.contains(secret)) || text.0.contains("127.0.0.1:") {
                return None;
            }
            for (i, label) in labels.iter().enumerate() {
                if text.0.trim() != label.text
                    || label.key.is_some_and(|key| !self.owner(entity, key))
                {
                    continue;
                }
                let mut min = Vec2::splat(f32::INFINITY);
                let mut max = Vec2::splat(f32::NEG_INFINITY);
                let mut valid = true;
                for glyph in &layout.glyphs {
                    let half = glyph.atlas_info.rect.size() * 0.5;
                    let origin = node.content_box().min + glyph.position;
                    for d in [
                        Vec2::new(-half.x, -half.y),
                        Vec2::new(half.x, -half.y),
                        Vec2::new(-half.x, half.y),
                        Vec2::new(half.x, half.y),
                    ] {
                        let p = transform.affine().transform_point2(origin + d);
                        if !screen().contains(p) || clip.is_some_and(|c| !c.contains_point(p)) {
                            valid = false;
                            break;
                        }
                        min = min.min(p);
                        max = max.max(p);
                    }
                    if !valid {
                        break;
                    }
                }
                if !valid || !min.is_finite() || !max.is_finite() {
                    continue;
                }
                let rect = Rect {
                    left: (min.x.floor() - 4.).max(0.) as usize,
                    top: (min.y.floor() - 4.).max(0.) as usize,
                    right: (max.x.ceil() + 4.).min(SIZE.0 as f32) as usize,
                    bottom: (max.y.ceil() + 4.).min(SIZE.1 as f32) as usize,
                };
                if rect.left < rect.right && rect.top < rect.bottom {
                    slots[i].push((camera, entity, rect));
                }
            }
        }
        if slots.iter().any(|x| x.len() != 1) {
            return None;
        }
        let camera = slots.first()?.first()?.0;
        if slots.iter().any(|s| s[0].0 != camera) {
            return None;
        }
        Some(Witness {
            state: self.state(),
            camera,
            anchors: slots
                .into_iter()
                .map(|mut x| {
                    let (_, e, r) = x.remove(0);
                    (e, r)
                })
                .collect(),
        })
    }
}
fn witness(world: &mut World, labels: &[Label], secret: &str) -> Option<Witness> {
    let mut state = SystemState::<Probe>::new(world);
    state.get(world).ok()?.witness(labels, secret)
}
fn pixels(width: u32, height: u32, rgb: &[u8], w: &Witness, world_visible: bool) -> bool {
    if (width, height) != SIZE || rgb.len() != width as usize * height as usize * 3 {
        return false;
    }
    for (_, r) in &w.anchors {
        let (mut ink, mut paper, mut low, mut high) = (0usize, 0usize, 255u16, 0u16);
        for y in r.top..r.bottom {
            for x in r.left..r.right {
                let i = (y * width as usize + x) * 3;
                let (a, b, c) = (rgb[i] as u16, rgb[i + 1] as u16, rgb[i + 2] as u16);
                let lum = (3 * a + 6 * b + c) / 10;
                low = low.min(lum);
                high = high.max(lum);
                ink += usize::from(lum < 135 && b >= a + 4 && c >= a + 4);
                paper += usize::from(a >= 145 && b >= 145 && c >= 105);
            }
        }
        if ink < 6 || paper < 20 || high.saturating_sub(low) < 60 {
            return false;
        }
    }
    if world_visible {
        // Independent broad scene region outside the left HUD and upper radio;
        // reject all-black/solid dark/loading backgrounds, not a visual rating.
        let (mut lit, mut n, mut lo, mut hi) = (0usize, 0usize, 255u16, 0u16);
        for y in (height as usize * 30 / 100..height as usize * 80 / 100).step_by(4) {
            for x in (width as usize * 45 / 100..width as usize * 77 / 100).step_by(4) {
                let i = (y * width as usize + x) * 3;
                let a = rgb[i] as u16;
                let b = rgb[i + 1] as u16;
                let c = rgb[i + 2] as u16;
                let l = (a + b + c) / 3;
                lit += usize::from(l > 48);
                n += 1;
                lo = lo.min(l);
                hi = hi.max(l);
            }
        }
        if n == 0 || lit * 10 < n || hi.saturating_sub(lo) < 40 {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
enum PhotoState {
    Pending,
    Retry(Instant),
    Accepted,
    Failed,
}
struct Photo {
    path: PathBuf,
    attempt: u8,
    state: PhotoState,
}
#[derive(Resource)]
struct Review {
    peer: Peer,
    profile: PathBuf,
    proof: PathBuf,
    exchange: PathBuf,
    step: u8,
    from: Instant,
    since: Instant,
    done: bool,
    baseline: Preferences,
    original: Vec<u8>,
    draft: Option<Preferences>,
    invite: Option<Invite>,
    relay: Option<Relay>,
    armed: Option<(Entity, Instant)>,
    field_end: Option<Entity>,
    release: Option<(KeyCode, Key)>,
    photo: Option<Photo>,
    captures: u8,
    epochs: Vec<u64>,
    host_epoch: Option<u64>,
    host_tick: Option<u64>,
}
impl Review {
    fn next(&mut self, step: u8) {
        self.step = step;
        self.since = Instant::now();
        self.armed = None;
        self.field_end = None;
        self.photo = None;
        info!("E191 PAIR {} stage={step}", self.peer.name());
    }
    fn age(&self) -> Duration {
        self.since.elapsed()
    }
    fn prefs_path(&self) -> PathBuf {
        self.profile.join("Eisplanet/einstellungen.toml")
    }
    fn original_disk(&self) -> bool {
        read_small(&self.prefs_path(), 8192).as_ref() == Some(&self.original)
    }
    fn no_save(&self) -> bool {
        absent(&self.profile.join("Eisplanet/spielstand.eis"))
    }
    fn secret(&self) -> &str {
        self.invite.as_ref().map_or("", |i| i.code.as_str())
    }
}
fn allowed_env(key: &str) -> bool {
    if matches!(key, "BEVY_ASSET_ROOT" | "CARGO_MANIFEST_DIR" | "RUST_LOG") {
        return false;
    }
    (!key.starts_with("EISPLANET_") && !key.starts_with("LUNEX_"))
        || matches!(
            key,
            FLAG | "EISPLANET_E191_REVIEW_PAIR_COMMIT"
                | "EISPLANET_TEST_WORLD"
                | "EISPLANET_REVIEW_SIZE"
                | "EISPLANET_VOLUME"
        )
}
fn prepare(peer: Peer) -> Option<Review> {
    if std::env::args_os().count() != 1
        || std::env::vars_os().any(|(k, _)| !allowed_env(&k.to_string_lossy()))
        || std::env::var("EISPLANET_VOLUME").ok().as_deref() != Some("1")
        || crate::review_ui::size() != SIZE
    {
        return None;
    }
    let id = build_id()?;
    let expected = std::env::var("EISPLANET_E191_REVIEW_PAIR_COMMIT").ok()?;
    if id.commit() != expected || id.version().contains("dirty") {
        return None;
    }
    let ctx = test_world::active();
    if ctx.mode() != Mode::Review {
        return None;
    }
    let root = ctx.root()?.to_owned();
    let profile = ctx.data_root()?.to_owned();
    let wanted = root.join(format!("{}-profile", peer.name()));
    let proof = root.join(format!("{}-proof", peer.name()));
    let exchange = root.join("exchange");
    let suffix = root.file_name()?.to_str()?.strip_prefix("e191-pair-")?;
    if suffix.is_empty()
        || !suffix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        || !local_folder(&root)
        || !local_folder(&profile)
        || !local_folder(&proof)
        || !local_folder(&exchange)
        || !local_folder(&profile.join("Eisplanet"))
        || profile != wanted
    {
        return None;
    }
    for var in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
        if PathBuf::from(std::env::var_os(var)?) != profile {
            return None;
        }
    }
    if read_small(&profile.join("e191-review.marker"), 128).as_deref() != Some(MARKER.as_bytes())
        || !absent(&profile.join("Eisplanet/spielstand.eis"))
        || fs::read_dir(&proof).ok()?.next().is_some()
    {
        return None;
    }
    if peer == Peer::Host && fs::read_dir(&exchange).ok()?.next().is_some() {
        return None;
    }
    if peer == Peer::Guest && Invite::parse(&read_small(&exchange.join(INVITE), 192)?).is_none() {
        return None;
    }
    let original = read_small(&profile.join("Eisplanet/einstellungen.toml"), 128)?;
    if original != INIT_PREFS {
        return None;
    }
    let baseline = Preferences::load();
    if baseline.master != 0. || baseline.language != LocalLanguage::De {
        return None;
    }
    Some(Review {
        peer,
        profile,
        proof,
        exchange,
        step: 0,
        from: Instant::now(),
        since: Instant::now(),
        done: false,
        baseline,
        original,
        draft: None,
        invite: None,
        relay: None,
        armed: None,
        field_end: None,
        release: None,
        photo: None,
        captures: 0,
        epochs: vec![],
        host_epoch: None,
        host_tick: None,
    })
}

fn widget(world: &mut World, key: &str) -> Option<Entity> {
    let mut q=world.query_filtered::<(Entity,&WidgetKey,&ComputedNode,&InheritedVisibility),Without<InteractionDisabled>>();
    let mut found = q
        .iter(world)
        .filter(|(_, k, n, v)| k.0 == key && !n.is_empty() && v.get())
        .map(|(e, _, _, _)| e);
    let e = found.next()?;
    found.next().is_none().then_some(e)
}
fn control_visible(world: &World, e: Entity) -> bool {
    let (Some(node), Some(t), Some(v), Some(info), Some(target)) = (
        world.get::<ComputedNode>(e),
        world.get::<UiGlobalTransform>(e),
        world.get::<InheritedVisibility>(e),
        world.get::<ComputedUiRenderTargetInfo>(e),
        world.get::<ComputedUiTargetCamera>(e),
    ) else {
        return false;
    };
    if !v.get()
        || node.is_empty()
        || info.physical_size() != UVec2::new(SIZE.0, SIZE.1)
        || world.get::<InteractionDisabled>(e).is_some()
    {
        return false;
    }
    let Some(camera) = target.get() else {
        return false;
    };
    let (Some(cam), Some(rt)) = (
        world.get::<Camera>(camera),
        world.get::<RenderTarget>(camera),
    ) else {
        return false;
    };
    if !cam.is_active
        || cam.viewport.is_some()
        || !(matches!(rt, RenderTarget::Window(WindowRef::Primary))
            || matches!(rt,RenderTarget::Window(WindowRef::Entity(id)) if world.get::<PrimaryWindow>(*id).is_some()))
    {
        return false;
    }
    let half = node.size() * 0.5;
    [
        -half,
        Vec2::new(half.x, -half.y),
        Vec2::new(-half.x, half.y),
        half,
    ]
    .into_iter()
    .all(|p| {
        let x = t.affine().transform_point2(p);
        screen().contains(x)
            && world
                .get::<CalculatedClip>(e)
                .is_none_or(|c| c.contains_point(x))
    })
}
fn arm(world: &mut World, r: &mut Review, key: &str) -> Option<Entity> {
    let e = widget(world, key)?;
    if world.resource::<InputFocus>().get() != Some(e) || !r.armed.is_some_and(|(id, _)| id == e) {
        world
            .resource_mut::<InputFocus>()
            .set(e, FocusCause::Navigated);
        r.armed = Some((e, Instant::now()));
        return None;
    }
    (r.armed
        .is_some_and(|(_, at)| at.elapsed() >= Duration::from_millis(150))
        && control_visible(world, e))
    .then_some(e)
}
fn key(
    world: &mut World,
    w: Entity,
    code: KeyCode,
    logical: Key,
    state: ButtonState,
    text: Option<&str>,
) {
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: logical,
        state,
        text: text.map(Into::into),
        repeat: false,
        window: w,
    });
}
fn press(
    world: &mut World,
    r: &mut Review,
    w: Entity,
    code: KeyCode,
    logical: Key,
    text: Option<&str>,
) {
    key(world, w, code, logical.clone(), ButtonState::Pressed, text);
    r.release = Some((code, logical));
}
fn action(world: &mut World, r: &mut Review, w: Entity, name: &str, next: u8) {
    if arm(world, r, name).is_some() {
        press(world, r, w, KeyCode::Enter, Key::Enter, None);
        r.next(next);
    }
}
fn edit_field(world: &mut World, r: &mut Review, w: Entity, name: &str, wanted: &str, next: u8) {
    let Some(e) = arm(world, r, name) else { return };
    let Some(edit) = world.get::<EditableText>(e) else {
        return;
    };
    let actual = edit.value().to_string();
    if actual == wanted {
        r.next(next);
        return;
    }
    if actual.is_empty() {
        press(
            world,
            r,
            w,
            KeyCode::KeyX,
            Key::Character("x".into()),
            Some(wanted),
        );
    } else if r.field_end != Some(e) {
        press(world, r, w, KeyCode::End, Key::End, None);
        r.field_end = Some(e);
    } else {
        press(world, r, w, KeyCode::Backspace, Key::Backspace, None);
    }
}
fn photo(
    world: &mut World,
    r: &mut Review,
    name: &str,
    labels: &'static [Label],
    world_visible: bool,
) -> Result<bool, &'static str> {
    if r.age() < Duration::from_millis(800) {
        return Ok(false);
    }
    let path = r.proof.join(name);
    let attempt = match &r.photo {
        None => 1,
        Some(p) if p.path == path => match p.state {
            PhotoState::Pending => return Ok(false),
            PhotoState::Accepted => return Ok(regular(&path)),
            PhotoState::Failed => return Err("screenshot readback/write failed"),
            PhotoState::Retry(at) => {
                if p.attempt >= MAX_ATTEMPTS {
                    return Err("actual visible pixel/semantic capture failed");
                }
                if at.elapsed() < Duration::from_millis(550) {
                    return Ok(false);
                }
                p.attempt + 1
            }
        },
        Some(_) => return Err("capture stage mismatch"),
    };
    // Make the actual Language row visible through the existing native focus
    // scroll path, never edit settings/focus ownership or modal state here.
    if matches!(
        name,
        "guest-settings-lost.png" | "guest-settings-rejoined.png"
    ) && arm(world, r, "menu:Change(Language, 1)").is_none()
    {
        return Ok(false);
    }
    let secret = r.secret().to_owned();
    let Some(before) = witness(world, labels, &secret) else {
        return Ok(false);
    };
    if !absent(&path) {
        return Err("screenshot already exists");
    }
    r.photo = Some(Photo {
        path: path.clone(),
        attempt,
        state: PhotoState::Pending,
    });
    world.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut review: ResMut<Review>, probe: Probe| {
            let Some(p) = review.photo.as_mut().filter(|p| {
                p.path == path && p.attempt == attempt && matches!(p.state, PhotoState::Pending)
            }) else {
                return;
            };
            let Ok(img) = event.image.clone().try_into_dynamic() else {
                p.state = PhotoState::Failed;
                return;
            };
            let rgb = img.to_rgb8();
            if probe.witness(labels, &secret).as_ref() != Some(&before)
                || !pixels(
                    rgb.width(),
                    rgb.height(),
                    rgb.as_raw(),
                    &before,
                    world_visible,
                )
            {
                p.state = PhotoState::Retry(Instant::now());
                return;
            }
            // Only accepted safe UI states are written; never write private or
            // rejected readbacks, or replace a prior proof.
            let temp = path.with_extension("pending.png");
            if !path.parent().is_some_and(local_folder)
                || !absent(&path)
                || create_file(&temp, b"").is_err()
            {
                p.state = PhotoState::Failed;
                return;
            }
            // Encode only our reserved temporary; the final file is also
            // create-new, so no existing proof is ever overwritten.
            let mut final_owned = false;
            let written = (|| -> Option<()> {
                rgb.save(&temp).ok()?;
                if !regular(&temp) || !path.parent().is_some_and(local_folder) {
                    return None;
                }
                let mut src = fs::File::open(&temp).ok()?;
                let mut dst = fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&path)
                    .ok()?;
                final_owned = true;
                io::copy(&mut src, &mut dst).ok()?;
                dst.sync_all().ok()?;
                Some(())
            })()
            .is_some();
            let _ = fs::remove_file(&temp);
            if !written {
                if final_owned {
                    let _ = fs::remove_file(&path);
                }
                p.state = PhotoState::Failed;
                return;
            }
            p.state = PhotoState::Accepted;
            review.captures += 1;
        },
    );
    Ok(false)
}

fn local_playing(world: &World, peer: Peer, expected: Link) -> bool {
    *world.resource::<State<GameState>>().get() == GameState::Playing
        && *world.resource::<Role>() == peer.role()
        && world.resource::<LocalPlayer>().0
            == if peer == Peer::Host {
                PlayerId::HOST
            } else {
                PlayerId::GUEST
            }
        && link(world.resource::<NetStatus>()) == expected
}
fn connected(world: &World, peer: Peer) -> bool {
    local_playing(world, peer, Link::Connected)
        && [PlayerId::HOST, PlayerId::GUEST].into_iter().all(|id| {
            world
                .resource::<Players>()
                .get(id)
                .is_some_and(|p| p.connected)
        })
}
fn same_round(world: &World, invite: &Invite) -> bool {
    let Some(volume) = world.get_resource::<IceWorld>().and_then(IceWorld::volume) else {
        return false;
    };
    let ledger = world.resource::<Ledger>();
    world.resource::<RoundInfo>().seed == invite.seed
        && volume.profile.seed.0 == invite.seed
        && volume.removed_m3() == 0.
        && ledger.money.to_bits() == invite.wallet_bits
        && ledger.earned == 0.
        && ledger.completed == 0
}
fn draft_equal(world: &World, r: &Review) -> bool {
    r.draft.as_ref() == Some(world.resource::<Preferences>()) && r.original_disk()
}
fn persisted(world: &World, r: &Review) -> bool {
    let Some(bytes) = read_small(&r.prefs_path(), 8192) else {
        return false;
    };
    bytes != r.original
        && std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| toml::from_str::<Preferences>(s).ok())
            .as_ref()
            == r.draft.as_ref()
        && r.draft.as_ref() == Some(world.resource::<Preferences>())
}
fn require_round(world: &World, r: &Review) -> Result<(), &'static str> {
    if r.invite.as_ref().is_some_and(|i| same_round(world, i)) {
        Ok(())
    } else {
        Err("actual shared volume seed/wallet changed or missing")
    }
}
fn mark(r: &Review, name: &str) -> Result<(), &'static str> {
    signal(&r.exchange, name)
}
fn saw(r: &Review, name: &str) -> bool {
    signaled(&r.exchange, name)
}
fn finish(world: &mut World, r: &mut Review, success: bool, reason: &'static str) {
    if r.done {
        return;
    }
    r.done = true;
    let pass = success && r.captures == r.peer.expected_captures() && r.no_save();
    let reason = if success && !pass {
        "incomplete actual capture count or unexpected save"
    } else {
        reason
    };
    let text = if pass {
        let id = build_id().expect("checked review build");
        let common = format!(
            "peer={}\nstatus=pass\nbuild_version={}\nbuild_commit={}\nlocal_loopback=true\npixel_gate=passed\naccepted_screenshots={}\nno_save=true\n",
            r.peer.name(),
            id.version(),
            id.commit(),
            r.captures
        );
        if r.peer == Peer::Host {
            format!(
                "{common}actual_host_ui=true\nreal_departures=2\nreal_reconnections=2\nhost_round_unchanged=true\nhost_preferences_unchanged=true\n"
            )
        } else {
            format!(
                "{common}actual_join_ui=true\nactual_loss_twice=true\nconscious_modal_transport_rejoin=true\nactual_cancel=true\nactual_apply=true\nactual_retry_ui=true\nlocal_epochs={},{},{}\nrelay_connections=3\n",
                r.epochs[0], r.epochs[1], r.epochs[2]
            )
        }
    } else {
        format!(
            "peer={}\nstatus=fail\nstage={}\nreason={}\n",
            r.peer.name(),
            r.step,
            reason
        )
    };
    let file = if pass { "pair.ok" } else { "pair.fail" };
    let written = create_file(&r.proof.join(file), text.as_bytes()).is_ok();
    info!(
        "E191 PAIR {} {} stage={} reason={}",
        r.peer.name(),
        if pass && written { "PASS" } else { "FAIL" },
        r.step,
        reason
    );
    world.write_message(if pass && written {
        AppExit::Success
    } else {
        AppExit::error()
    });
}
fn host_frame(world: &mut World, r: &mut Review, w: Entity) -> Result<(), &'static str> {
    if r.step >= 4 && world.resource::<Preferences>() != &r.baseline {
        return Err("host local preferences unexpectedly changed");
    }
    if r.step >= 5 {
        require_round(world, r)?;
        if Some(world.resource::<SnapshotEpoch>().0) != r.host_epoch || !r.original_disk() {
            return Err("host round or isolated prefs changed during reconnect");
        }
    }
    match r.step {
        0 => action(world, r, w, "menu:OpenHost", 1),
        1 => action(world, r, w, "menu:AdvancedHost", 2),
        2 => edit_field(world, r, w, "field:Port", "0", 3),
        3 => action(world, r, w, "menu:Host", 4),
        4 => {
            if local_playing(world, Peer::Host, Link::Waiting)
                && *world.resource::<InputMode>() == InputMode::Menu
            {
                let info = world.resource::<HostInfo>();
                let (Some(port), Some(code)) = (info.port, info.code.clone()) else {
                    return Ok(());
                };
                let ledger = world.resource::<Ledger>();
                let invite = Invite {
                    port,
                    code,
                    seed: world.resource::<RoundInfo>().seed,
                    wallet_bits: ledger.money.to_bits(),
                };
                if !same_round(world, &invite) {
                    return Err("new actual UI host volume is not fresh");
                }
                invite.publish(&r.exchange)?;
                r.invite = Some(invite);
                r.host_epoch = Some(world.resource::<SnapshotEpoch>().0);
                r.host_tick = Some(
                    world
                        .resource::<IceWorld>()
                        .volume()
                        .unwrap()
                        .simulation_tick,
                );
                r.next(5);
            }
        }
        5 => action(world, r, w, "menu:Resume", 6),
        6 => {
            if connected(world, Peer::Host)
                && *world.resource::<InputMode>() == InputMode::Play
                && saw(r, "guest-joined-1")
                && photo(world, r, "host-play.png", HUD, true)?
            {
                mark(r, "host-first-view")?;
                r.next(7);
            }
        }
        7 | 9 => {
            let n = if r.step == 7 { 1 } else { 2 };
            let cut = if n == 1 { "guest-cut-1" } else { "guest-cut-2" };
            if saw(r, cut)
                && local_playing(world, Peer::Host, Link::Waiting)
                && world
                    .resource::<Players>()
                    .get(PlayerId::GUEST)
                    .is_some_and(|p| !p.connected)
            {
                let tick = world
                    .resource::<IceWorld>()
                    .volume()
                    .unwrap()
                    .simulation_tick;
                if r.host_tick.is_none_or(|old| tick <= old)
                    || *world.resource::<InputMode>() != InputMode::Play
                {
                    return Err("host did not continue actual simulation during guest loss");
                }
                r.host_tick = Some(tick);
                mark(r, if n == 1 { "host-lost-1" } else { "host-lost-2" })?;
                r.next(r.step + 1);
            }
        }
        8 => {
            if saw(r, "guest-rejoined-1")
                && connected(world, Peer::Host)
                && *world.resource::<InputMode>() == InputMode::Play
            {
                mark(r, "host-online-2")?;
                r.next(9);
            }
        }
        10 => {
            if saw(r, "guest-finished")
                && connected(world, Peer::Host)
                && *world.resource::<InputMode>() == InputMode::Play
            {
                let tick = world
                    .resource::<IceWorld>()
                    .volume()
                    .unwrap()
                    .simulation_tick;
                if r.host_tick.is_none_or(|old| tick <= old) {
                    return Err("host did not advance after second rejoin");
                }
                mark(r, "host-finished")?;
                finish(
                    world,
                    r,
                    true,
                    "actual host UI + two real guest departures and rejoins",
                );
            }
        }
        _ => return Err("bad host review stage"),
    }
    Ok(())
}
fn guest_frame(world: &mut World, r: &mut Review, w: Entity) -> Result<(), &'static str> {
    if let Some(relay) = &r.relay {
        if !relay.healthy() {
            return Err("unscheduled local TCP fault or failed relay");
        }
    }
    if (4..15).contains(&r.step)
        && *world.resource::<State<GameState>>().get() == GameState::Playing
    {
        require_round(world, r)?;
    }
    match r.step {
        0 => {
            if r.invite.is_none() {
                let invite = Invite::parse(
                    &read_small(&r.exchange.join(INVITE), 192)
                        .ok_or("private actual HostInfo missing")?,
                )
                .ok_or("invalid private rendezvous")?;
                let relay = Relay::start(invite.port)?;
                r.invite = Some(invite);
                r.relay = Some(relay);
            }
            action(world, r, w, "menu:OpenJoin", 1);
        }
        1 => {
            let address = r.relay.as_ref().unwrap().address();
            edit_field(world, r, w, "field:Address", &address, 2);
        }
        2 => {
            let code = r.invite.as_ref().unwrap().code.clone();
            edit_field(world, r, w, "field:Code", &code, 3);
        }
        3 => action(world, r, w, "menu:Join", 4),
        4 => {
            if connected(world, Peer::Guest) && *world.resource::<InputMode>() == InputMode::Play {
                require_round(world, r)?;
                if world.resource::<Preferences>() != &r.baseline || !r.original_disk() {
                    return Err("guest baseline prefs changed before first join");
                }
                if photo(world, r, "guest-play.png", HUD, true)? {
                    r.epochs.push(world.resource::<SnapshotEpoch>().0);
                    mark(r, "guest-joined-1")?;
                    r.next(5);
                }
            }
        }
        5 => {
            press(world, r, w, KeyCode::Escape, Key::Escape, None);
            r.next(6);
        }
        6 => {
            if connected(world, Peer::Guest)
                && *world.resource::<InputMode>() == InputMode::Menu
                && photo(world, r, "guest-pause.png", PAUSE_DE, false)?
            {
                r.next(7);
            }
        }
        7 => action(world, r, w, "menu:Options", 8),
        8 => action(world, r, w, "menu:Change(Language, 1)", 9),
        9 => {
            let mut expected = r.baseline.clone();
            expected.language = LocalLanguage::En;
            if world.resource::<Preferences>() == &expected
                && *world.resource::<InputMode>() == InputMode::Menu
                && widget(world, "menu:ApplyOptions").is_some()
                && saw(r, "host-first-view")
            {
                if !r.original_disk() || !connected(world, Peer::Guest) {
                    return Err("settings draft not local before real loss");
                }
                r.draft = Some(expected);
                mark(r, "guest-cut-1")?;
                r.relay.as_ref().unwrap().cut(1)?;
                r.next(10);
            }
        }
        10 => {
            if local_playing(world, Peer::Guest, Link::Lost)
                && saw(r, "host-lost-1")
                && r.relay.as_ref().unwrap().closed.load(Ordering::Acquire) >= 1
            {
                if !draft_equal(world, r) || *world.resource::<InputMode>() != InputMode::Menu {
                    return Err(
                        "conscious settings lost its unsaved transaction after actual disconnect",
                    );
                }
                if photo(world, r, "guest-settings-lost.png", SETTINGS_EN, false)? {
                    // Settings intentionally forbids Retry while its modal owns
                    // input. This one test transport request specifically
                    // exercises preservation over actual Connecting/Ready;
                    // a separate real UI Retry after Apply is verified below.
                    let address = r.relay.as_ref().unwrap().address();
                    let code = r.invite.as_ref().unwrap().code.clone();
                    world
                        .resource_mut::<NetRequests>()
                        .0
                        .push(NetRequest::Join { address, code });
                    r.next(11);
                }
            }
        }
        11 => {
            if connected(world, Peer::Guest) && world.resource::<SnapshotEpoch>().0 > r.epochs[0] {
                if !draft_equal(world, r) || *world.resource::<InputMode>() != InputMode::Menu {
                    return Err("real Ready hid or replaced conscious settings");
                }
                if photo(world, r, "guest-settings-rejoined.png", SETTINGS_EN, false)? {
                    r.epochs.push(world.resource::<SnapshotEpoch>().0);
                    mark(r, "guest-rejoined-1")?;
                    r.next(12);
                }
            }
        }
        12 => {
            press(world, r, w, KeyCode::Escape, Key::Escape, None);
            r.next(13);
        }
        13 => {
            if *world.resource::<InputMode>() == InputMode::Menu
                && widget(world, "menu:Resume").is_some()
            {
                if world.resource::<Preferences>() != &r.baseline
                    || !r.original_disk()
                    || !connected(world, Peer::Guest)
                {
                    return Err(
                        "real Cancel did not restore original transaction or resumed automatically",
                    );
                }
                action(world, r, w, "menu:Options", 14);
            }
        }
        14 => action(world, r, w, "menu:Change(Language, 1)", 15),
        15 => {
            if draft_equal(world, r) {
                action(world, r, w, "menu:ApplyOptions", 16);
            }
        }
        16 => {
            require_round(world, r)?;
            if *world.resource::<InputMode>() == InputMode::Menu
                && connected(world, Peer::Guest)
                && persisted(world, r)
                && widget(world, "menu:Resume").is_some()
                && saw(r, "host-online-2")
                && photo(world, r, "guest-pause-applied.png", APPLIED_EN, false)?
            {
                mark(r, "guest-cut-2")?;
                r.relay.as_ref().unwrap().cut(2)?;
                r.next(17);
            }
        }
        17 => {
            if local_playing(world, Peer::Guest, Link::Lost)
                && saw(r, "host-lost-2")
                && r.relay.as_ref().unwrap().closed.load(Ordering::Acquire) >= 2
            {
                if *world.resource::<InputMode>() != InputMode::Menu || !persisted(world, r) {
                    return Err("conscious pause/apply state changed at second real loss");
                }
                // Actual enabled Retry button; wait for its clipped layout to
                // scroll into view before Enter, without recording endpoint.
                action(world, r, w, "menu:Retry", 18);
            }
        }
        18 => {
            if connected(world, Peer::Guest) && world.resource::<SnapshotEpoch>().0 > r.epochs[1] {
                require_round(world, r)?;
                if *world.resource::<InputMode>() != InputMode::Menu || !persisted(world, r) {
                    return Err(
                        "real UI Retry incorrectly auto-resumed conscious pause or changed applied prefs",
                    );
                }
                if r.relay.as_ref().unwrap().accepted.load(Ordering::Acquire) != 3 {
                    return Err("actual bounded TCP rejoin count mismatch");
                }
                if photo(world, r, "guest-pause-rejoined.png", PAUSE_EN, false)? {
                    r.epochs.push(world.resource::<SnapshotEpoch>().0);
                    mark(r, "guest-finished")?;
                    r.next(19);
                }
            }
        }
        19 => {
            if saw(r, "host-finished") {
                if r.epochs.len() != 3 || !persisted(world, r) {
                    return Err("final verified rejoin/apply state incomplete");
                }
                finish(
                    world,
                    r,
                    true,
                    "actual local UI join, conscious settings transport rejoin, Cancel/Apply, actual native Retry",
                );
            }
        }
        _ => return Err("bad guest review stage"),
    }
    Ok(())
}
fn frame(world: &mut World) {
    world.resource_scope(|world, mut r: Mut<Review>| {
        if r.done {
            return;
        }
        if r.from.elapsed() > TIME_LIMIT || r.age() > STEP_LIMIT {
            finish(world, &mut r, false, "bounded condition timeout");
            return;
        }
        if !r.no_save() {
            finish(world, &mut r, false, "unexpected save in isolated review");
            return;
        }
        let mut q = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let Ok(w) = q.single(world) else {
            return;
        };
        if let Some((code, logical)) = r.release.take() {
            key(world, w, code, logical, ButtonState::Released, None);
            return;
        }
        if r.step == 0
            && (*world.resource::<State<GameState>>().get() != GameState::Menu
                || *world.resource::<Role>() != Role::Solo
                || *world.resource::<InputMode>() != InputMode::Menu
                || world.resource::<Preferences>() != &r.baseline)
        {
            if r.age() < Duration::from_secs(2) {
                return;
            }
            finish(
                world,
                &mut r,
                false,
                "not actual fresh main menu/default isolated prefs",
            );
            return;
        }
        let result = if r.peer == Peer::Host {
            host_frame(world, &mut r, w)
        } else {
            guest_frame(world, &mut r, w)
        };
        if let Err(reason) = result {
            finish(world, &mut r, false, reason);
        }
    });
}
pub(super) fn install(app: &mut App) {
    let Ok(flag) = std::env::var(FLAG) else {
        return;
    };
    let Some(review) = Peer::parse(&flag).and_then(prepare) else {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("E191 PAIR refused: exact fresh marked profile/build/flags required");
            exit.write(AppExit::error());
        });
        return;
    };
    app.insert_resource(review)
        .add_systems(PreUpdate, frame.before(InputSystems));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e191_pair_strict_private_invite_and_flag_parser() {
        let sample = b"E191PAIR/1\nport=34567\ncode=23456789\nseed=42\nwallet=0\n";
        assert!(Invite::parse(sample).is_some());
        for bad in [
            "E191PAIR/1\nport=0\ncode=23456789\nseed=42\nwallet=0\n",
            "E191PAIR/1\nport=34567\ncode=0ABCDEF1\nseed=42\nwallet=0\n",
            "E191PAIR/1\nport=34567\ncode=23456789\nseed=42\nwallet=0\naddress=external\n",
            "E191PAIR/1\nport=34567\ncode=23456789\nseed=42\nwallet=18446744073709551615\n",
        ] {
            assert!(Invite::parse(bad.as_bytes()).is_none());
        }
        for bad in [
            "EISPLANET_E191_REVIEW",
            "EISPLANET_REVIEW_CASE",
            "EISPLANET_REVIEW_PNG",
            "EISPLANET_START",
            "EISPLANET_E191_REVIEW_PAIR_PROOF",
            "LUNEX_TEST",
            "EISPLANET_MIDGAME_REVIEW_DIR",
        ] {
            assert!(!allowed_env(bad));
        }
        assert!(
            allowed_env(FLAG)
                && allowed_env("EISPLANET_TEST_WORLD")
                && allowed_env("EISPLANET_VOLUME")
        );
        assert_eq!(Peer::parse("host"), Some(Peer::Host));
        assert_eq!(Peer::parse("other"), None);
    }
    #[test]
    fn e191_pair_fault_relay_real_three_local_connections_and_own_cut() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let relay = Relay::start(listener.local_addr().unwrap().port()).unwrap();
        fn wait(mut ready: impl FnMut() -> bool) {
            let until = Instant::now() + Duration::from_secs(3);
            while !ready() {
                assert!(Instant::now() < until);
                thread::sleep(Duration::from_millis(1));
            }
        }
        for n in 1..=3 {
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, relay.port)).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut accepted = None;
            wait(|| {
                if let Ok((s, a)) = listener.accept() {
                    assert!(a.ip().is_loopback());
                    accepted = Some(s);
                }
                accepted.is_some()
            });
            let mut host = accepted.unwrap();
            // Windows accepted streams may inherit nonblocking from the listener.
            host.set_nonblocking(false).unwrap();
            host.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            client.write_all(b"actual guest bytes").unwrap();
            let mut b = [0; 18];
            host.read_exact(&mut b).unwrap();
            assert_eq!(&b, b"actual guest bytes");
            host.write_all(b"actual host bytes").unwrap();
            let mut b = [0; 17];
            client.read_exact(&mut b).unwrap();
            assert_eq!(&b, b"actual host bytes");
            assert_eq!(relay.accepted.load(Ordering::Acquire), n);
            assert!(relay.healthy());
            if n <= 2 {
                relay.cut(n).unwrap();
                wait(|| relay.closed.load(Ordering::Acquire) == n);
                let mut b = [0];
                fn actually_closed(result: io::Result<usize>) -> bool {
                    match result {
                        Ok(0) => true,
                        Err(e) => matches!(
                            e.kind(),
                            io::ErrorKind::ConnectionReset
                                | io::ErrorKind::ConnectionAborted
                                | io::ErrorKind::BrokenPipe
                                | io::ErrorKind::NotConnected
                        ),
                        _ => false,
                    }
                }
                assert!(actually_closed(client.read(&mut b)));
                assert!(actually_closed(host.read(&mut b)));
            }
        }
        assert_eq!(relay.accepted.load(Ordering::Acquire), 3);
        assert!(relay.cut(3).is_err());
    }

    #[test]
    fn e191_pair_pixel_gate_rejects_flat_or_nonmatching_readback() {
        let state = Semantic {
            role: Role::Guest,
            game: GameState::Playing,
            mode: InputMode::Menu,
            link: Link::Connected,
            epoch: 1,
            prefs: Preferences::default(),
        };
        let w = Witness {
            state,
            camera: Entity::PLACEHOLDER,
            anchors: vec![(
                Entity::PLACEHOLDER,
                Rect {
                    left: 10,
                    top: 10,
                    right: 100,
                    bottom: 40,
                },
            )],
        };
        let black = vec![0u8; SIZE.0 as usize * SIZE.1 as usize * 3];
        assert!(!pixels(SIZE.0, SIZE.1, &black, &w, false));
        assert!(!pixels(960, 540, &black, &w, false));
        let flat = vec![215u8; black.len()];
        assert!(!pixels(SIZE.0, SIZE.1, &flat, &w, false));
        // Negative-only unit fixtures: no synthesized pixel success may be
        // used as native proof. Actual semantic witness and readback required.
    }
}
