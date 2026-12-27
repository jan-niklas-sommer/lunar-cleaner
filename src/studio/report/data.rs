//! E187 report data and consent state. No engine, save system, network or raw log input.
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const REDACTED: &str = "[Vertraulicher Inhalt entfernt]";
const MAX_LINES: usize = 6;
const MAX_LINE: usize = 150;
const MAX_INPUT_BYTES: usize = 4_096;
static UNIQUE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildId {
    version: String,
    commit: String,
}
impl BuildId {
    /// Adapter receives only validated build metadata, never a package path or manifest blob.
    pub fn new(version: &str, commit: &str) -> Result<Self, &'static str> {
        let core = version.split(['-', '+']).next().unwrap_or("");
        let parts: Vec<_> = core.split('.').collect();
        if version.len() > 48
            || parts.len() != 3
            || !parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            || !version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
            || !matches!(commit.len(), 40 | 64)
            || !commit
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("Build-ID ungültig");
        }
        Ok(Self {
            version: version.into(),
            commit: commit.into(),
        })
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn commit(&self) -> &str {
        &self.commit
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Menu,
    HomeBase,
    OpenIce,
    Vehicle,
    Shop,
    Nature,
    Machines,
    Connection,
}
impl Scene {
    pub fn label(self) -> &'static str {
        match self {
            Self::Menu => "Hauptmenü",
            Self::HomeBase => "Homebase / Hangar",
            Self::OpenIce => "Offene Eisfläche",
            Self::Vehicle => "Fahrzeug",
            Self::Shop => "Mobiler Katalog",
            Self::Nature => "Natur / Küste",
            Self::Machines => "Maschinen",
            Self::Connection => "Verbindungsdialog",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricGroup {
    Frame,
    Gpu,
    Cpu,
    Ram,
    Network,
}
impl MetricGroup {
    pub const ALL: [Self; 5] = [Self::Frame, Self::Gpu, Self::Cpu, Self::Ram, Self::Network];
    pub fn label(self) -> &'static str {
        match self {
            Self::Frame => "Frame",
            Self::Gpu => "GPU",
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Network => "Netz-Messwerte",
        }
    }
    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection(u8);
impl Selection {
    pub fn contains(self, group: MetricGroup) -> bool {
        self.0 & group.bit() != 0
    }
    pub fn toggle(&mut self, group: MetricGroup) {
        self.0 ^= group.bit();
    }
}

/// A manually enumerated allowlist. No free-form metric keys, identities, graph history, device
/// names, paths, clock timestamps, addresses, tokens, or arbitrary DiagnosticsStore.
#[derive(Clone, Debug, Default)]
pub struct NumericMetrics {
    pub frame_count: Option<usize>,
    pub mean_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub fps: Option<f64>,
    pub gpu_render_ms: Option<f64>,
    pub cpu_process_percent: Option<f64>,
    pub ram_process_gib: Option<f64>,
    pub net_rtt_ms: Option<f64>,
    pub net_tx_kib_s: Option<f64>,
    pub net_rx_kib_s: Option<f64>,
}
impl NumericMetrics {
    /// These are numeric sanity limits, not gameplay/balancing constants.
    fn val(x: Option<f64>, max: f64, unit: &str) -> String {
        match x.filter(|x| x.is_finite() && *x >= 0. && *x <= max) {
            Some(x) => format!("{x:.2} {unit}"),
            None => "nicht verfügbar".into(),
        }
    }
    pub fn rows(&self, selected: Selection) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if selected.contains(MetricGroup::Frame) {
            out.push((
                "Frames im Fenster",
                self.frame_count
                    .filter(|v| *v > 0 && *v <= 100_000)
                    .map(|v| v.to_string())
                    .unwrap_or("nicht verfügbar".into()),
            ));
            out.push(("Frame-Durchschnitt", Self::val(self.mean_ms, 60_000., "ms")));
            out.push(("Frame P95", Self::val(self.p95_ms, 60_000., "ms")));
            out.push(("FPS", Self::val(self.fps, 100_000., "FPS")));
        }
        if selected.contains(MetricGroup::Gpu) {
            out.push((
                "GPU Rendergraph (nicht Auslastung)",
                Self::val(self.gpu_render_ms, 60_000., "ms"),
            ));
        }
        if selected.contains(MetricGroup::Cpu) {
            out.push((
                "CPU Prozess",
                Self::val(self.cpu_process_percent, 100_000., "%"),
            ));
        }
        if selected.contains(MetricGroup::Ram) {
            out.push((
                "RAM Prozess",
                Self::val(self.ram_process_gib, 1_000_000., "GiB"),
            ));
        }
        if selected.contains(MetricGroup::Network) {
            out.push(("RTT (gemessen)", Self::val(self.net_rtt_ms, 60_000., "ms")));
            out.push((
                "Netz Senden",
                Self::val(self.net_tx_kib_s, 100_000_000., "KiB/s"),
            ));
            out.push((
                "Netz Empfangen",
                Self::val(self.net_rx_kib_s, 100_000_000., "KiB/s"),
            ));
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct SafeSteps {
    lines: Vec<String>,
    redacted: usize,
}
impl SafeSteps {
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    pub fn redacted_count(&self) -> usize {
        self.redacted
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
fn sensitive(line: &str) -> bool {
    let v = line.to_lowercase();
    // Conservative whole-line redaction: no guesses about where a secret value ends.
    let marks = [
        "einladung",
        "invite",
        "raumcode",
        "join code",
        "code=",
        "code:",
        "token",
        "bearer",
        "password",
        "passwort",
        "api_key",
        "apikey",
        "api key",
        "secret",
        "authorization",
        "private key",
        "access key",
        "credential",
        "benutzerpfad",
        "user path",
        "user home",
        "home directory",
        "ip adresse",
        "ip-adresse",
        "adresse",
        "address",
        "host=",
        "hostname=",
        "localhost",
        "http:",
        "https:",
        "file:",
        "www.",
        "discord.gg",
        "steamcommunity",
        "/users/",
        "/home/",
        "/tmp/",
        "/etc/",
        "/var/",
        "/mnt/",
        "/root/",
        "/appdata/",
        "appdata",
        "spielstand.eis",
        "einstellungen.toml",
    ];
    if marks.iter().any(|m| v.contains(m))
        || v.contains('@')
        || v.contains('\\')
        || v.contains(":/")
        || v.contains("::")
        || v.starts_with('/') || line.chars().any(|c| {
        c.is_control() && c != '\t'
            || matches!(c, '\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}')
    }) {
        return true;
    }
    // The existing game uses 8 symbols from this alphabet (transport.rs); a pasted
    // unlabeled code-shaped tokens (uppercase or containing digits) are omitted,
    // including separated pairs. Ordinary prose such as "Fahrzeug" must stay readable;
    // unmarked arbitrary words cannot be classified as secrets, hence explicit human review.
    let alphabet = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    let looks_like_code = |s: &str| {
        let compact: Vec<_> = s
            .bytes()
            .filter(|b| b.is_ascii_alphanumeric())
            .map(|b| b.to_ascii_uppercase())
            .collect();
        compact.len() == 8
            && compact.iter().all(|b| alphabet.contains(b))
            && (s.bytes().any(|b| b.is_ascii_digit())
                || s.bytes()
                    .filter(|b| b.is_ascii_alphabetic())
                    .all(|b| b.is_ascii_uppercase()))
    };
    let chunks: Vec<_> = line
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
        .collect();
    if chunks.iter().any(|w| looks_like_code(w))
        || chunks.windows(2).any(|w| {
            let n = w[0].len() + w[1].len();
            n == 8
                && w[0].len() >= 3
                && w[1].len() >= 3
                && looks_like_code(&format!("{}{}", w[0], w[1]))
        })
    {
        return true;
    }
    for raw in line.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | ';' | '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | '='
            )
    }) {
        let word = raw.trim_matches(|c| matches!(c, '.' | ':' | '!' | '?'));
        if word.starts_with('/')
            || [".de", ".com", ".net", ".org", ".io", ".local", ".gg"]
                .iter()
                .any(|s| word.to_ascii_lowercase().ends_with(s))
        {
            return true;
        }
        let bytes = word.as_bytes();
        let digit = bytes.iter().any(|b| b.is_ascii_digit());
        let letters = bytes.iter().any(|b| b.is_ascii_alphabetic());
        let ip: Vec<_> = word.split('.').collect();
        if ip.len() == 4 && ip.iter().all(|p| p.parse::<u8>().is_ok()) {
            return true;
        }
        if word.matches(':').count() >= 2
            && word.bytes().all(|b| b.is_ascii_hexdigit() || b == b':')
        {
            return true;
        }
        if bytes.len() >= 12
            && digit
            && letters
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(b))
        {
            return true;
        }
        if bytes.len() >= 8 && bytes.iter().all(|b| b.is_ascii_digit()) {
            return true;
        }
        if bytes.len() >= 6
            && word.contains('-')
            && bytes
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'-')
        {
            return true;
        }
    }
    false
}
pub fn sanitize_steps(input: &str) -> SafeSteps {
    if input.len() > MAX_INPUT_BYTES {
        return SafeSteps {
            lines: vec![REDACTED.into()],
            redacted: 1,
        };
    }
    let mut redacted = 0;
    let mut lines = Vec::new();
    for line in input
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_LINES)
    {
        if line == REDACTED || sensitive(line) {
            redacted += 1;
            lines.push(REDACTED.into());
        } else {
            // Do not truncate an unsafe value; the entire line has already been checked.
            lines.push(line.replace('\t', " ").chars().take(MAX_LINE).collect());
        }
    }
    SafeSteps { lines, redacted }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewClass {
    Unknown,
    Sensitive,
    /// Host must certify a dedicated isolated render target and the currently visible
    /// scene with no invitation, paths, secrets, overlay, real private user content, etc.
    CertifiedIsolated,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewStamp {
    pub epoch: u64,
    pub class: ViewClass,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureTicket {
    serial: u64,
    stamp: ViewStamp,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageState {
    None,
    AwaitingConsent,
    Pending,
    Ready,
    Blocked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Capture {
    None,
    Awaiting(ViewStamp),
    Pending(CaptureTicket),
    Ready(CaptureTicket),
    Blocked,
}

/// Trusted production adapter only: the E198 game module creates this from its typed,
/// sanitized draft. No file-imported bytes or arbitrary user payload may enter here.
/// Standalone E187 remains usable without any gameplay module or extra file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportSupplement {
    bytes: Vec<u8>,
    de: Vec<(&'static str, String)>,
    en: Vec<(&'static str, String)>,
    marker: Option<(CaptureTicket, [u16; 4])>,
}
impl ReportSupplement {
    pub(crate) const FILE_NAME: &'static str = "fundort.toml";
    pub(crate) fn new(
        bytes: Vec<u8>,
        de: Vec<(&'static str, String)>,
        en: Vec<(&'static str, String)>,
        marker: Option<(CaptureTicket, [u16; 4])>,
    ) -> Option<Self> {
        let rows_ok = |rows: &[(&str, String)]| {
            !rows.is_empty()
                && rows.len() <= 16
                && rows.iter().all(|(k, v)| k.len() <= 64 && v.len() <= 4096)
        };
        if bytes.is_empty()
            || bytes.len() > 16 * 1024
            || std::str::from_utf8(&bytes).is_err()
            || !rows_ok(&de)
            || !rows_ok(&en)
            || marker.is_some_and(|(_, [l, t, r, b])| {
                r > 10000 || b > 10000 || r.saturating_sub(l) < 200 || b.saturating_sub(t) < 200
            })
        {
            return None;
        }
        Some(Self {
            bytes,
            de,
            en,
            marker,
        })
    }
    pub(crate) fn rows(&self, english: bool) -> &[(&'static str, String)] {
        if english { &self.en } else { &self.de }
    }
    pub(crate) fn has_marker(&self) -> bool {
        self.marker.is_some()
    }
    pub(crate) fn paint(
        &self,
        ticket: CaptureTicket,
        width: u32,
        height: u32,
        rgb: &mut [u8],
    ) -> Result<(), String> {
        let Some((approved, [l, t, r, b])) = self.marker else {
            return Ok(());
        };
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(3));
        if ticket != approved
            || !(16..=4096).contains(&width)
            || !(16..=4096).contains(&height)
            || len != Some(rgb.len())
        {
            return Err("Bildmarkierung ungültig".into());
        }
        let pixel = |n: u16, size: u32| ((u64::from(n) * u64::from(size - 1)) / 10000) as u32;
        let (l, t, r, b) = (
            pixel(l, width),
            pixel(t, height),
            pixel(r, width),
            pixel(b, height),
        );
        if r <= l || b <= t {
            return Err("Bildmarkierung zu klein".into());
        }
        let thick = (width.min(height) / 360).clamp(1, 5);
        for y in t..=b {
            for x in l..=r {
                let d = (x - l).min(r - x).min(y - t).min(b - y);
                let color = if d < thick {
                    [0x17, 0x3d, 0x42]
                } else if d < thick * 2 {
                    [0xf5, 0xb2, 0x72]
                } else {
                    continue;
                };
                let idx = (y as usize * width as usize + x as usize) * 3;
                rgb[idx..idx + 3].copy_from_slice(&color);
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct ReportSession {
    build: BuildId,
    scene: Scene,
    steps: SafeSteps,
    metrics: NumericMetrics,
    selection: Selection,
    view: ViewStamp,
    capture: Capture,
    serial: u64,
    revision: u64,
    reviewing: Option<u64>,
    closed: bool,
    supplement: Option<ReportSupplement>,
}
impl ReportSession {
    pub fn new(build: BuildId, scene: Scene, metrics: NumericMetrics) -> Self {
        Self {
            build,
            scene,
            steps: sanitize_steps(""),
            metrics,
            selection: Selection::default(),
            view: ViewStamp {
                epoch: 0,
                class: ViewClass::Unknown,
            },
            capture: Capture::None,
            serial: 0,
            revision: 0,
            reviewing: None,
            closed: false,
            supplement: None,
        }
    }
    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.reviewing = None;
    }
    pub(crate) fn supplement(&self) -> Option<&ReportSupplement> {
        self.supplement.as_ref()
    }
    pub(crate) fn set_supplement(&mut self, supplement: Option<ReportSupplement>) -> bool {
        if self.closed
            || supplement
                .as_ref()
                .and_then(|s| s.marker)
                .is_some_and(|(t, _)| Some(t) != self.ready_ticket())
        {
            return false;
        }
        if self.supplement != supplement {
            self.supplement = supplement;
            self.touch();
        }
        true
    }
    fn revoke_annotation(&mut self) {
        if self.supplement.as_ref().is_some_and(|s| s.marker.is_some()) {
            self.supplement = None;
        }
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn build(&self) -> &BuildId {
        &self.build
    }
    pub fn scene(&self) -> Scene {
        self.scene
    }
    pub fn steps(&self) -> &SafeSteps {
        &self.steps
    }
    pub fn selection(&self) -> Selection {
        self.selection
    }
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        self.metrics.rows(self.selection)
    }
    pub fn replace_metrics(&mut self, values: NumericMetrics) {
        if !self.closed {
            self.metrics = values;
            self.touch();
        }
    }
    pub fn view(&self) -> ViewStamp {
        self.view
    }
    pub fn edit_steps(&mut self, entered: &str) {
        if self.closed {
            return;
        }
        self.steps = sanitize_steps(entered);
        self.touch();
    }
    pub fn toggle_metric(&mut self, group: MetricGroup) {
        if !self.closed {
            self.selection.toggle(group);
            self.touch();
        }
    }
    /// Invalidate every asynchronous consent whenever the *certified* view generation changes.
    /// Returning from a sensitive or unknown view demands a new separate image consent.
    pub fn set_view(&mut self, view: ViewStamp) {
        if self.closed {
            return;
        }
        if view != self.view {
            self.revoke_annotation();
            self.view = view;
            self.capture = if view.class == ViewClass::CertifiedIsolated {
                Capture::None
            } else {
                Capture::Blocked
            };
            self.touch();
        }
    }
    pub fn image_state(&self) -> ImageState {
        match self.capture {
            Capture::None => ImageState::None,
            Capture::Awaiting(_) => ImageState::AwaitingConsent,
            Capture::Pending(_) => ImageState::Pending,
            Capture::Ready(_) => ImageState::Ready,
            Capture::Blocked => ImageState::Blocked,
        }
    }
    pub fn offer_image(&mut self) -> bool {
        if self.closed {
            return false;
        }
        self.revoke_annotation();
        self.touch();
        if self.view.class != ViewClass::CertifiedIsolated {
            self.capture = Capture::Blocked;
            return false;
        }
        self.capture = Capture::Awaiting(self.view);
        true
    }
    pub fn consent_image(&mut self) -> Option<CaptureTicket> {
        if self.closed
            || self.view.class != ViewClass::CertifiedIsolated
            || self.capture != Capture::Awaiting(self.view)
        {
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        let t = CaptureTicket {
            serial: self.serial,
            stamp: self.view,
        };
        self.capture = Capture::Pending(t);
        self.touch();
        Some(t)
    }
    pub fn capture_still_authorized(&self, t: CaptureTicket) -> bool {
        !self.closed
            && self.view.class == ViewClass::CertifiedIsolated
            && t.stamp == self.view
            && self.capture == Capture::Pending(t)
    }
    /// Pixel adapter must call this before retaining or exposing a capture result.
    pub fn accept_image(&mut self, t: CaptureTicket) -> bool {
        if !self.capture_still_authorized(t) {
            return false;
        }
        self.capture = Capture::Ready(t);
        self.touch();
        true
    }
    pub fn ready_ticket(&self) -> Option<CaptureTicket> {
        if self.closed || self.view.class != ViewClass::CertifiedIsolated {
            return None;
        }
        match self.capture {
            Capture::Ready(t) if t.stamp == self.view => Some(t),
            _ => None,
        }
    }
    pub fn remove_image(&mut self) {
        if !self.closed {
            self.revoke_annotation();
            self.capture = Capture::None;
            self.touch();
        }
    }
    pub fn request_review(&mut self) -> bool {
        if self.closed
            || (self.steps.is_empty() && self.supplement.is_none())
            || matches!(self.capture, Capture::Pending(_) | Capture::Awaiting(_))
        {
            return false;
        }
        self.reviewing = Some(self.revision);
        true
    }
    pub fn reviewing(&self) -> bool {
        !self.closed && self.reviewing == Some(self.revision)
    }
    pub fn cancel_review(&mut self) {
        self.reviewing = None;
    }
    pub fn confirm_export(&mut self) -> Option<ExportPlan> {
        if !self.reviewing() {
            return None;
        }
        self.reviewing = None;
        Some(ExportPlan {
            build: self.build.clone(),
            scene: self.scene,
            steps: self.steps.clone(),
            rows: self.rows(),
            ticket: self.ready_ticket(),
            revision: self.revision,
            supplement: self.supplement.clone(),
        })
    }
    pub fn plan_still_current(&self, plan: &ExportPlan) -> bool {
        !self.closed && self.revision == plan.revision && self.ready_ticket() == plan.ticket
    }
    pub fn discard(&mut self) {
        self.closed = true;
        self.steps = sanitize_steps("");
        self.metrics = NumericMetrics::default();
        self.selection = Selection::default();
        self.capture = Capture::None;
        self.supplement = None;
        self.touch();
    }
    pub fn mark_exported(&mut self) {
        self.discard();
    }
}

#[derive(Debug)]
pub struct ExportPlan {
    build: BuildId,
    scene: Scene,
    steps: SafeSteps,
    rows: Vec<(&'static str, String)>,
    ticket: Option<CaptureTicket>,
    revision: u64,
    supplement: Option<ReportSupplement>,
}
impl ExportPlan {
    pub(crate) fn supplement(&self) -> Option<&ReportSupplement> {
        self.supplement.as_ref()
    }
    pub fn image_ticket(&self) -> Option<CaptureTicket> {
        self.ticket
    }
    fn plain_text(&self) -> String {
        let mut out = format!(
            "Eisplanet | Lokaler Playtestbericht\nBuild {} / {}\nSzene: {}\n\nReproduzierbare Schritte\n",
            self.build.version(),
            self.build.commit(),
            self.scene.label()
        );
        for (i, line) in self.steps.lines.iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, line));
        }
        out.push_str("\nFreigegebene Messwerte\n");
        if self.rows.is_empty() {
            out.push_str("Keine Messwerte ausgewählt.\n");
        }
        for (k, v) in &self.rows {
            out.push_str(&format!("{k}: {v}\n"));
        }
        out.push_str(if self.ticket.is_some() {
            "\nBild: screenshot.png (separat freigegeben)\n"
        } else {
            "\nBild: nicht enthalten\n"
        });
        if let Some(extra) = &self.supplement {
            out.push_str("\nFreiwilliger Fundort / Feedback (fundort.toml)\n");
            for (k, v) in extra.rows(false) {
                out.push_str(&format!("{k}: {v}\n"));
            }
        }
        out
    }
    fn html(&self) -> String {
        let mut html = String::from(
            "<!doctype html><html lang=\"de\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src 'self' file:\"><title>Eisplanet | Lokaler Playtestbericht</title><style>body{background:#0b1821;color:#e8f4fb;font:16px system-ui,sans-serif;max-width:900px;margin:40px auto;padding:0 20px}main{background:#112733;border:1px solid #31545f;border-radius:12px;padding:24px}h1{font-size:30px;margin:8px 0;color:#e8f4fb}h2{font-size:20px;margin-top:24px;color:#8ce5f6}.mono{font-family:monospace;overflow-wrap:anywhere;color:#b8d3df}.tag{color:#ffb36b;font-size:13px;font-weight:700;letter-spacing:1.5px}li{margin:8px 0;overflow-wrap:anywhere}table{width:100%;border-collapse:collapse}td,th{text-align:left;padding:9px;border-bottom:1px solid #31545f}img{max-width:100%;height:auto;border-radius:8px}footer{color:#b8d3df;font-size:13px;margin-top:20px}</style><main><div class=\"tag\">EISPLANET / LOKAL / FREIGEGEBEN</div><h1>Playtestbericht</h1>",
        );
        html.push_str(&format!("<p class=\"mono\">Build {} · {}</p><p>Szene: {}</p><h2>Reproduzierbare Schritte</h2><ol>",
            escape(self.build.version()), escape(self.build.commit()), escape(self.scene.label())));
        for s in &self.steps.lines {
            html.push_str(&format!("<li>{}</li>", escape(s)));
        }
        html.push_str("</ol><h2>Freigegebene Messwerte</h2>");
        if self.rows.is_empty() {
            html.push_str("<p>Keine Messwerte ausgewählt.</p>");
        } else {
            html.push_str("<table><tbody>");
            for (k, v) in &self.rows {
                html.push_str(&format!(
                    "<tr><th scope=\"row\">{}</th><td>{}</td></tr>",
                    escape(k),
                    escape(v)
                ));
            }
            html.push_str("</tbody></table>");
        }
        html.push_str("<h2>Freiwilliger Screenshot</h2>");
        html.push_str(if self.ticket.is_some() { "<p>Separat freigegeben.</p><img src=\"screenshot.png\" alt=\"Freigegebene isolierte Spielansicht\">" } else { "<p>Kein Bild enthalten.</p>" });
        if let Some(extra) = &self.supplement {
            html.push_str("<h2>Freiwilliger Fundort / Feedback (fundort.toml)</h2><table><tbody>");
            for (k, v) in extra.rows(false) {
                html.push_str(&format!(
                    "<tr><th scope=\"row\">{}</th><td>{}</td></tr>",
                    escape(k),
                    escape(v).replace('\n', "<br>")
                ));
            }
            html.push_str("</tbody></table>");
        }
        html.push_str("<footer>Lokaler Bericht · Kein automatischer Upload · Keine vollständigen Saves oder Verbindungsdaten.</footer></main></html>");
        html
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn no_reparse(path: &Path) -> bool {
    for p in path.ancestors() {
        if let Ok(meta) = fs::symlink_metadata(p) {
            if meta.file_type().is_symlink() {
                return false;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return false;
                }
            }
        }
    }
    true
}
fn validate_destination(dest: &Path) -> Result<PathBuf, String> {
    if !dest.is_absolute()
        || dest
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        || dest.file_name().is_none()
        || dest.exists()
        || !no_reparse(dest)
    {
        return Err("Nur ein neuer, absoluter lokaler Berichtsordner ist zulässig".into());
    }
    let parent = dest.parent().ok_or("Berichtsordner ohne Elternordner")?;
    if !parent.is_dir() {
        return Err("Elternordner fehlt".into());
    }
    // Never use the actual shared game-save directory. The value is only checked, never exported.
    for key in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
        if let Some(base) = std::env::var_os(key) {
            let protected = PathBuf::from(base).join("Eisplanet");
            #[cfg(windows)]
            let overlaps = {
                let a = dest.to_string_lossy().replace('/', "\\").to_lowercase();
                let b = protected
                    .to_string_lossy()
                    .replace('/', "\\")
                    .to_lowercase();
                a == b || a.starts_with(&(b.clone() + "\\")) || b.starts_with(&(a + "\\"))
            };
            #[cfg(not(windows))]
            let overlaps = dest.starts_with(&protected) || protected.starts_with(dest);
            if overlaps {
                return Err("Spielerdatenpfad darf nicht als Berichtsziel verwendet werden".into());
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Refuse UNC/device prefixes and network paths; core host selects a local directory.
        let first = dest.components().next().unwrap();
        if !matches!(first, Component::Prefix(p) if matches!(p.kind(), std::path::Prefix::Disk(_)))
        {
            return Err("Nur lokaler Laufwerkspfad".into());
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        use std::os::windows::ffi::OsStrExt;
        let drive = dest.ancestors().last().ok_or("Laufwerkswurzel fehlt")?;
        let root: Vec<u16> = drive
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // Windows reports 2=removable, 3=fixed; mapped network drives are 4.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3) {
            return Err("Nur lokales festes oder Wechsellaufwerk".into());
        }
        let _ = fs::metadata(parent)
            .map_err(|e| e.to_string())?
            .file_attributes();
    }
    Ok(parent.to_path_buf())
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
/// A final explicit consent plan and optional current, separately approved image writer.
/// Never call this exporter when the view changes after taking the plan. No package is
/// created by preview, capture or discard. No full saves or user-generated filenames.
pub fn export_local<F>(
    session: &mut ReportSession,
    plan: ExportPlan,
    dest: &Path,
    image: Option<(CaptureTicket, F)>,
) -> Result<(), String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    if !session.plan_still_current(&plan) {
        return Err("Vorschau nicht mehr aktuell".into());
    }
    if image.as_ref().map(|(t, _)| *t) != plan.ticket {
        return Err("Bild stimmt nicht mit separater Freigabe überein".into());
    }
    let parent = validate_destination(dest)?;
    let stage = parent.join(format!(
        ".e187-stage-{}-{}-{}",
        std::process::id(),
        UNIQUE.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "Uhr ungültig")?
            .as_nanos()
    ));
    fs::create_dir(&stage).map_err(|e| e.to_string())?;
    let result = (|| {
        write_new(&stage.join("report.txt"), plan.plain_text().as_bytes())?;
        write_new(&stage.join("report.html"), plan.html().as_bytes())?;
        if let Some(extra) = plan.supplement() {
            write_new(&stage.join(ReportSupplement::FILE_NAME), &extra.bytes)?;
        }
        if let Some((_, writer)) = image {
            let path = stage.join("screenshot.png");
            writer(&path)?;
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !meta.file_type().is_file()
                || meta.len() < 24
                || meta.len() > 32 * 1024 * 1024
                || !no_reparse(&path)
            {
                return Err("Bilddatei ungültig".into());
            }
            use std::io::Read;
            let mut signature = [0; 8];
            File::open(&path)
                .and_then(|mut f| f.read_exact(&mut signature))
                .map_err(|e| e.to_string())?;
            if &signature != b"\x89PNG\r\n\x1a\n" {
                return Err("Nur PNG-Bilddatei zulässig".into());
            }
        }
        if dest.exists() || !no_reparse(&stage) {
            return Err("Berichtsziel wurde verändert".into());
        }
        fs::rename(&stage, dest).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        // Only files created by this invocation, no recursive deletion or unrelated data.
        for f in [
            "report.txt",
            "report.html",
            "screenshot.png",
            ReportSupplement::FILE_NAME,
        ] {
            let _ = fs::remove_file(stage.join(f));
        }
        let _ = fs::remove_dir(&stage);
    }
    if result.is_ok() {
        session.mark_exported();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> ReportSession {
        ReportSession::new(
            BuildId::new("0.1.0", &"a".repeat(40)).unwrap(),
            Scene::HomeBase,
            NumericMetrics {
                mean_ms: Some(12.3),
                p95_ms: Some(20.),
                fps: Some(f64::NAN),
                gpu_render_ms: Some(3.),
                cpu_process_percent: Some(12.),
                ..Default::default()
            },
        )
    }
    #[test]
    fn privacy_redacts_paths_codes_addresses_and_opaque_tokens() {
        let s = sanitize_steps(
            "Open gate\nInvite: X7TEST-ABC\nC:\\Users\\FakePerson\\save.eis\nfoo@example.invalid\nToken=private-test\n123.45.67.89",
        );
        assert_eq!(s.redacted_count(), 5);
        assert!(s.text().contains("Open gate"));
        for k in [
            "X7TEST",
            "FakePerson",
            "example.invalid",
            "private-test",
            "123.45",
        ] {
            assert!(!s.text().contains(k));
        }
        assert!(sanitize_steps("ABCD-EFGH").text().contains(REDACTED));
        assert_eq!(sanitize_steps("Fahrzeug besteigen.").redacted_count(), 0);
        for code in ["Q7M4Z8J2", "q7m4-z8j2", "Q7M4 Z8J2", "ABCDEFGH"] {
            assert!(sanitize_steps(code).text().contains(REDACTED));
        }
    }
    #[test]
    fn selected_metrics_only_and_no_unavailable_zero() {
        let mut s = session();
        s.toggle_metric(MetricGroup::Frame);
        let rows = s.rows();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].1, "12.30 ms");
        assert_eq!(rows[3].1, "nicht verfügbar");
        assert!(!rows.iter().any(|r| r.0.contains("CPU")));
    }
    #[test]
    fn separate_consent_and_revocation() {
        let mut s = session();
        assert!(!s.offer_image());
        assert!(s.consent_image().is_none());
        s.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::CertifiedIsolated,
        });
        assert!(s.consent_image().is_none());
        assert!(s.offer_image());
        let t = s.consent_image().unwrap();
        assert!(s.capture_still_authorized(t));
        s.set_view(ViewStamp {
            epoch: 2,
            class: ViewClass::Sensitive,
        });
        assert!(!s.accept_image(t));
        assert!(s.ready_ticket().is_none());
        s.set_view(ViewStamp {
            epoch: 3,
            class: ViewClass::CertifiedIsolated,
        });
        assert!(s.consent_image().is_none());
        s.offer_image();
        let t = s.consent_image().unwrap();
        assert!(s.accept_image(t));
        s.edit_steps("Open gate");
        assert!(s.request_review());
        let plan = s.confirm_export().unwrap();
        s.set_view(ViewStamp {
            epoch: 4,
            class: ViewClass::Unknown,
        });
        assert!(!s.plan_still_current(&plan));
    }
    #[test]
    fn explicit_review_and_abort() {
        let mut s = session();
        assert!(!s.request_review());
        s.edit_steps("Open gate");
        assert!(s.request_review());
        s.edit_steps("Open shop");
        assert!(!s.reviewing());
        assert!(s.confirm_export().is_none());
        assert!(s.request_review());
        let p = s.confirm_export().unwrap();
        assert!(s.plan_still_current(&p));
        s.discard();
        assert!(!s.plan_still_current(&p));
        assert!(s.steps().is_empty());
    }
    #[test]
    fn build_metadata_and_escape() {
        assert!(BuildId::new("0.1.0", "C:\\Users\\fake").is_err());
        assert_eq!(escape("<>&\"'"), "&lt;&gt;&amp;&quot;&#39;");
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    fn test_root(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "e187-{}-{}-{}",
            name,
            std::process::id(),
            UNIQUE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    fn draft() -> ReportSession {
        let mut s = ReportSession::new(
            BuildId::new("0.1.0", &"f".repeat(40)).unwrap(),
            Scene::HomeBase,
            NumericMetrics {
                mean_ms: Some(10.),
                ..Default::default()
            },
        );
        s.edit_steps("Open gate\nInvite: DEMO-SECRET-19\nC:\\Users\\Synthetic\\private.txt");
        s.toggle_metric(MetricGroup::Frame);
        s
    }
    type Writer = fn(&Path) -> Result<(), String>;
    #[test]
    fn local_text_report_readback_and_reject_second_export() {
        let root = test_root("text");
        let dest = root.join("local report");
        let mut s = draft();
        assert!(s.request_review());
        let plan = s.confirm_export().unwrap();
        export_local::<Writer>(&mut s, plan, &dest, None).unwrap();
        assert!(s.is_closed());
        let txt = fs::read_to_string(dest.join("report.txt")).unwrap();
        let html = fs::read_to_string(dest.join("report.html")).unwrap();
        assert!(txt.contains("Open gate") && txt.contains("10.00 ms"));
        assert!(!txt.contains("DEMO-SECRET") && !txt.contains("Synthetic"));
        assert!(html.contains("Open gate") && html.contains("10.00 ms"));
        assert!(!html.contains("<img ") && !html.contains("http://") && !html.contains("https://"));
        assert!(!dest.join("screenshot.png").exists());
        assert!(!s.request_review());
        fs::remove_file(dest.join("report.txt")).unwrap();
        fs::remove_file(dest.join("report.html")).unwrap();
        fs::remove_dir(dest).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn image_requires_separate_matching_ticket_and_rollback_on_writer_error() {
        let root = test_root("image");
        let dest = root.join("new report");
        let mut s = draft();
        s.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::CertifiedIsolated,
        });
        s.offer_image();
        let ticket = s.consent_image().unwrap();
        assert!(s.accept_image(ticket));
        assert!(s.request_review());
        let plan = s.confirm_export().unwrap();
        assert!(export_local::<Writer>(&mut s, plan, &dest, None).is_err());
        assert!(!dest.exists() && fs::read_dir(&root).unwrap().next().is_none());
        assert!(s.request_review());
        let plan = s.confirm_export().unwrap();
        assert!(
            export_local(
                &mut s,
                plan,
                &dest,
                Some((ticket, |p: &Path| {
                    fs::write(p, b"partial").unwrap();
                    Err("writer failure".into())
                }))
            )
            .is_err()
        );
        assert!(!dest.exists() && fs::read_dir(&root).unwrap().next().is_none());
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn discard_and_stale_plan_create_nothing() {
        let root = test_root("stale");
        let dest = root.join("new report");
        let mut s = draft();
        assert!(s.request_review());
        let plan = s.confirm_export().unwrap();
        s.discard();
        assert!(export_local::<Writer>(&mut s, plan, &dest, None).is_err());
        assert!(!dest.exists() && fs::read_dir(&root).unwrap().next().is_none());
        fs::remove_dir(root).unwrap();
    }
}

#[cfg(test)]
mod e198_export_tests {
    use super::*;
    fn draft() -> ReportSession {
        let mut s = ReportSession::new(
            BuildId::new("0.1.0", &"a".repeat(40)).unwrap(),
            Scene::OpenIce,
            NumericMetrics::default(),
        );
        s.edit_steps("Walk to gate");
        s
    }
    fn extra(marker: Option<(CaptureTicket, [u16; 4])>) -> ReportSupplement {
        ReportSupplement::new(
            b"schema = 1\ncategory = \"visual\"\n".to_vec(),
            vec![
                ("Kategorie", "Bild / Welt".into()),
                ("Freitext", "<gate>\nseam".into()),
            ],
            vec![
                ("Category", "Visual / world".into()),
                ("Feedback", "<gate>\nseam".into()),
            ],
            marker,
        )
        .unwrap()
    }
    #[test]
    fn e198_old_report_bytes_and_new_atomic_attachment_are_separate() {
        let mut s = draft();
        assert!(s.request_review());
        let original = s.confirm_export().unwrap();
        let old_txt = original.plain_text();
        let old_html = original.html();
        assert!(!old_txt.contains("fundort.toml"));
        assert!(!old_html.contains("fundort.toml"));
        assert!(s.set_supplement(Some(extra(None))));
        assert!(!s.plan_still_current(&original));
        assert!(!s.reviewing());
        s.request_review();
        let plan = s.confirm_export().unwrap();
        assert!(plan.html().contains("&lt;gate&gt;<br>seam"));
        assert!(!plan.html().contains("<gate>"));
        let path = std::env::temp_dir().join(format!(
            "e198-attachment-{}-{}",
            std::process::id(),
            UNIQUE.fetch_add(1, Ordering::Relaxed)
        ));
        assert!(!path.exists());
        export_local::<fn(&Path) -> Result<(), String>>(&mut s, plan, &path, None).unwrap();
        assert_eq!(
            fs::read(path.join(ReportSupplement::FILE_NAME)).unwrap(),
            extra(None).bytes
        );
        assert!(
            fs::read_to_string(path.join("report.txt"))
                .unwrap()
                .contains("<gate>\nseam")
        );
        assert!(!path.join("screenshot.png").exists());
        for f in [ReportSupplement::FILE_NAME, "report.txt", "report.html"] {
            fs::remove_file(path.join(f)).unwrap();
        }
        fs::remove_dir(path).unwrap();
        let mut s = draft();
        s.set_supplement(Some(extra(None)));
        s.set_supplement(None);
        s.request_review();
        let cleared = s.confirm_export().unwrap();
        assert_eq!(cleared.plain_text(), old_txt);
        assert_eq!(cleared.html(), old_html);
    }
    #[test]
    fn e198_marker_plan_invalidates_on_ticket_or_view_change() {
        let mut s = draft();
        s.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::CertifiedIsolated,
        });
        s.offer_image();
        let t = s.consent_image().unwrap();
        s.accept_image(t);
        let x = extra(Some((t, [500, 500, 3500, 3500])));
        let mut rgb = vec![127; 64 * 64 * 3];
        x.paint(t, 64, 64, &mut rgb).unwrap();
        assert!(rgb.iter().any(|v| *v != 127));
        assert!(s.set_supplement(Some(x.clone())));
        s.request_review();
        let plan = s.confirm_export().unwrap();
        s.set_view(ViewStamp {
            epoch: 2,
            class: ViewClass::Sensitive,
        });
        assert!(!s.plan_still_current(&plan));
        assert!(s.supplement().is_none());
        assert!(!s.set_supplement(Some(x)));
    }
}
