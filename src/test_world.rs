//! E234 process-wide, explicitly marked local test-world isolation.
//! No hidden CLI cheat, no mutation of the environment or normal profile.
//! Bootstrap is called before constructing plugins or reading Preferences.
use bevy::prelude::*;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

pub const ROOT_ENV: &str = "EISPLANET_TEST_WORLD";
pub const ROOT_MARKER: &str = ".eisplanet-test-world";
const CLAIM: &str = ".eisplanet-test-profile";
const LOCK: &str = ".eisplanet-test-lock";
const ROOT_HEADER: &str = "EISPLANET_TEST_WORLD_V1";
const CLAIM_HEADER: &str = "EISPLANET_TEST_PROFILE_V1";
const TEST_PROTOCOL_BIT: u32 = 1 << 31;
pub const SANDBOX_START_MONEY: f64 = 1_000_000_000.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Review,
    Demo,
    Sandbox,
}
impl Mode {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "review" => Self::Review,
            "demo" => Self::Demo,
            "sandbox" => Self::Sandbox,
            _ => return None,
        })
    }
    fn key(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Review => "review",
            Self::Demo => "demo",
            Self::Sandbox => "sandbox",
        }
    }
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Review => Some("TESTWELT / REVIEW"),
            Self::Demo => Some("TESTWELT / DEMO"),
            Self::Sandbox => Some("TESTWELT / SANDBOX"),
        }
    }
}
#[derive(Resource, Clone, Debug)]
pub struct Context {
    mode: Mode,
    root: Option<PathBuf>,
    profile: Option<PathBuf>,
    canonical_root: Option<PathBuf>,
}
impl Default for Context {
    fn default() -> Self {
        Self::NORMAL
    }
}
impl Context {
    const NORMAL: Self = Self {
        mode: Mode::Normal,
        root: None,
        profile: None,
        canonical_root: None,
    };
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn is_isolated(&self) -> bool {
        self.mode != Mode::Normal
    }
    pub fn label(&self) -> Option<&'static str> {
        self.mode.label()
    }
    pub fn data_root(&self) -> Option<&Path> {
        self.profile.as_deref()
    }
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
    pub fn default_slot(&self) -> Option<PathBuf> {
        self.profile
            .as_ref()
            .map(|p| p.join("Eisplanet").join("spielstand.eis"))
    }
    /// Recheck the real local preferences target on every load/write, rather
    /// than relying exclusively on the successful process-start validation.
    /// A regular game keeps its historical path behaviour unchanged.
    pub fn check_preferences_path(&self, path: &Path) -> Result<(), String> {
        if !self.is_isolated() {
            return Ok(());
        }
        let expected = self
            .data_root()
            .ok_or_else(|| fail("Testprofil fehlt"))?
            .join("Eisplanet/einstellungen.toml");
        let actual = self.contained(path, false)?;
        if actual != self.contained(&expected, false)? {
            return Err(fail(
                "Einstellungen liegen nicht im freigegebenen Testprofil",
            ));
        }
        if !absent(path) {
            regular(path)?;
        }
        Ok(())
    }

    /// All actual isolated file I/O must remain inside the same marked root.
    /// Official paths may not be marked test paths, including canonical targets.
    pub fn check_save_path(&self, path: &Path, write: bool) -> Result<(), String> {
        if !self.is_isolated() {
            reject_official_marked(path)?;
            // A copied isolated save outside its original marker cannot become
            // a regular target just because the user chose that filename.
            if write && fs::metadata(path).is_ok_and(|m| m.is_file()) {
                let mut magic = [0; 8];
                if File::open(path)
                    .and_then(|mut f| f.read_exact(&mut magic))
                    .is_ok()
                    && &magic == crate::save::depth::TEST_SAVE_MAGIC
                {
                    return Err("Testspielstand kann nicht regulär überschrieben werden.".into());
                }
            }
            return Ok(());
        }
        let canonical = self.contained(path, false)?;
        if path
            .extension()
            .and_then(|x| x.to_str())
            .is_none_or(|x| !x.eq_ignore_ascii_case("eis") && !x.eq_ignore_ascii_case("eisplanet"))
        {
            return Err(
                "Testspielstände müssen eine eigene .eis- oder .eisplanet-Datei im markierten Testordner sein."
                    .into(),
            );
        }
        if self.mode != Mode::Sandbox
            && self
                .default_slot()
                .and_then(|p| canonical_missing(&p).ok())
                .as_ref()
                == Some(&canonical)
        {
            // Preview of a nonexistent normal-looking test slot is allowed,
            // but the ordinary Save button must not create that slot.
            if write || !absent(path) {
                return Err("Im Review-/Demomodus nur ausdrücklich benannte isolierte Testspielstände verwenden.".into());
            }
        }
        // Even a manually copied official file inside a marked root must never
        // be overwritten by a test run. Read only the fixed kind prefix.
        if let Some(meta) = metadata_optional(path)? {
            if !meta.is_file() {
                return Err("Testspielstand ist keine reguläre Datei.".into());
            }
            regular(path)?;
            let mut file = File::open(path).map_err(|_| fail("Testspielstand nicht lesbar"))?;
            let mut magic = [0; 8];
            file.read_exact(&mut magic)
                .map_err(|_| fail("Testspielstandkopf nicht lesbar"))?;
            if &magic != crate::save::depth::TEST_SAVE_MAGIC {
                return Err(fail(
                    "regulären oder unmarkierten Spielstand im Testmodus nicht lesen/überschreiben",
                ));
            }
        }
        Ok(())
    }
    fn contained(&self, path: &Path, allow_root: bool) -> Result<PathBuf, String> {
        absolute_local(path)?;
        no_links(path)?;
        let resolved = canonical_missing(path)?;
        let root = self
            .canonical_root
            .as_ref()
            .ok_or("Kein isolierter Testordner.")?;
        if !resolved.starts_with(root) || (!allow_root && resolved == *root) {
            return Err("Testpfad liegt außerhalb des markierten Testordners.".into());
        }
        Ok(resolved)
    }
}
static NORMAL: Context = Context::NORMAL;
static ACTIVE: OnceLock<Context> = OnceLock::new();
// Holds an OS file lock for the entire executable lifetime. Persistent small
// lock file is never deleted; a crashed process releases its kernel lease.
static PROFILE_LEASE: OnceLock<File> = OnceLock::new();
pub fn active() -> &'static Context {
    ACTIVE.get().unwrap_or(&NORMAL)
}
pub fn is_isolated() -> bool {
    active().is_isolated()
}
pub fn sandbox_enabled() -> bool {
    active().mode() == Mode::Sandbox
}
pub fn for_world(world: &World) -> &Context {
    world.get_resource::<Context>().unwrap_or_else(|| active())
}
pub fn official_progress_allowed(world: &World) -> bool {
    !for_world(world).is_isolated()
}
pub fn tunnel_allowed() -> bool {
    !is_isolated()
}
pub fn network_protocol_for(ctx: &Context, base: u32) -> u32 {
    assert_eq!(base & TEST_PROTOCOL_BIT, 0);
    base | if ctx.is_isolated() {
        TEST_PROTOCOL_BIT
    } else {
        0
    }
}
pub fn network_protocol(base: u32) -> u32 {
    network_protocol_for(active(), base)
}
/// Isolated peers are explicitly local IPv4 loopback; no DNS aliases, credentials,
/// remote addresses, network paths or public tunnel forwarding from the UI.
pub fn loopback_only_address(address: &str) -> bool {
    let address = address.trim();
    let address = address.strip_prefix("ws://").unwrap_or(address);
    address
        .strip_prefix("127.0.0.1:")
        .and_then(|p| p.parse::<u16>().ok())
        .is_some_and(|p| p != 0)
        && address
            .strip_prefix("127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Default)]
struct Startup {
    args: Vec<OsString>,
    env: BTreeMap<String, OsString>,
}
impl Startup {
    fn current() -> Self {
        Self {
            args: std::env::args_os().skip(1).collect(),
            env: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?.to_ascii_uppercase(), v)))
                .collect(),
        }
    }
    fn get(&self, key: &str) -> Option<&OsString> {
        self.env.get(key)
    }
    fn effective_args(&self) -> Vec<OsString> {
        if self.args.is_empty() {
            self.get("EISPLANET_START")
                .and_then(|s| s.to_str())
                .map(|s| s.split_whitespace().map(OsString::from).collect())
                .unwrap_or_default()
        } else {
            self.args.clone()
        }
    }
    fn demo(&self) -> bool {
        self.effective_args().iter().any(|a| a == "--demo")
            || self.get("EISPLANET_DEMO").is_some_and(|v| v == "1")
    }
    fn review(&self) -> bool {
        self.env.keys().any(|k| {
            k.starts_with("EISPLANET_REVIEW_")
                || k.starts_with("EISPLANET_E191_REVIEW")
                || k.starts_with("EISPLANET_E226_")
                || k.starts_with("LUNEX_")
                || matches!(
                    k.as_str(),
                    "EISPLANET_GROVE_PAIR_ROOT"
                        | "EISPLANET_E98_PAIR_RAY_FILE"
                        | "EISPLANET_ICE_REVIEW"
                        | "EISPLANET_MACHINE_VIEW"
                        | "EISPLANET_NATURE_REVIEW"
                        | "EISPLANET_WEAR_PERF"
                        | "EISPLANET_JETPACK_FX_TRACE"
                        | "EISPLANET_E69_NOFX"
                        | "EISPLANET_E69_NO_VIEW_FILL"
                        | "EISPLANET_E99_CHEAP"
                        | "EISPLANET_E112_FULL_ROUNDTRIP"
                        | "EISPLANET_MIDGAME_REVIEW_DIR"
                        | "EISPLANET_E96_REVIEW_DIR"
                )
        }) || self.effective_args().iter().any(|a| a == "--save-and-exit")
    }
    fn data_root(&self) -> Option<PathBuf> {
        if cfg!(windows) {
            self.get("LOCALAPPDATA").map(PathBuf::from)
        } else {
            self.get("XDG_DATA_HOME").map(PathBuf::from).or_else(|| {
                if self.get(ROOT_ENV).is_none() {
                    self.home().map(|p| p.join(".local/share"))
                } else {
                    None
                }
            })
        }
    }
    fn home(&self) -> Option<PathBuf> {
        self.get(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
    }
}
fn fail(s: &str) -> String {
    format!("Testwelt verweigert: {s}")
}
fn absolute_local(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(fail("nur absolute, eindeutige lokale Pfade"));
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
        {
            return Err(fail("kein UNC-/Geräte-/Netzpfad"));
        }
    }
    Ok(())
}
fn metadata_optional(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(fail("Pfadmetadaten nicht prüfbar")),
    }
}
fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}
fn reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        return meta.file_attributes() & 0x400 != 0;
    }
    #[cfg(not(windows))]
    {
        false
    }
}
#[cfg(windows)]
fn one_link(path: &Path, _meta: &fs::Metadata) -> Result<bool, String> {
    use std::{ffi::c_void, mem::MaybeUninit, os::windows::io::AsRawHandle};
    #[repr(C)]
    struct Info {
        attributes: u32,
        created: [u32; 2],
        accessed: [u32; 2],
        modified: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut Info) -> i32;
    }
    // Metadata-only query on an opened regular file, no payload bytes read.
    let file = File::open(path).map_err(|_| fail("Dateiverknüpfungen nicht prüfbar"))?;
    let mut info = MaybeUninit::<Info>::uninit();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(fail("Dateiverknüpfungen nicht prüfbar"));
    }
    let info = unsafe { info.assume_init() };
    Ok(info.links == 1 && info.attributes & 0x400 == 0)
}
#[cfg(unix)]
fn one_link(_path: &Path, meta: &fs::Metadata) -> Result<bool, String> {
    use std::os::unix::fs::MetadataExt;
    Ok(meta.nlink() == 1)
}
#[cfg(not(any(windows, unix)))]
fn one_link(_: &Path, _: &fs::Metadata) -> Result<bool, String> {
    Err(fail("Dateiverknüpfungsprüfung nicht verfügbar"))
}
pub(crate) fn regular(path: &Path) -> Result<(), String> {
    let m = metadata_optional(path)?.ok_or_else(|| fail("erwartete Datei fehlt"))?;
    if !m.is_file() || reparse(&m) || !one_link(path, &m)? {
        return Err(fail("Datei ist verknüpft oder nicht regulär"));
    }
    Ok(())
}
fn no_links(path: &Path) -> Result<(), String> {
    for (i, p) in path.ancestors().enumerate() {
        if let Some(m) = metadata_optional(p)? {
            if reparse(&m) || (i > 0 && !m.is_dir()) {
                return Err(fail("verlinkter/Reparse-Pfad oder ungültiger Elternordner"));
            }
            if i == 0 && !m.is_dir() {
                regular(p)?;
            }
        }
    }
    Ok(())
}
pub(crate) fn local_dir(path: &Path) -> Result<PathBuf, String> {
    absolute_local(path)?;
    no_links(path)?;
    if !metadata_optional(path)?.is_some_and(|m| m.is_dir()) {
        return Err(fail("erwarteter Testordner fehlt"));
    }
    path.canonicalize()
        .map_err(|_| fail("Testordner nicht auflösbar"))
}
fn canonical_missing(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| fail("Arbeitsordner fehlt"))?
            .join(path)
    };
    let mut current = absolute.as_path();
    let mut tail = Vec::new();
    loop {
        match fs::symlink_metadata(current) {
            Ok(_) => {
                let mut p = current
                    .canonicalize()
                    .map_err(|_| fail("Pfad nicht auflösbar"))?;
                for part in tail.iter().rev() {
                    p.push(part);
                }
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tail.push(
                    current
                        .file_name()
                        .ok_or_else(|| fail("Pfad nicht auflösbar"))?
                        .to_os_string(),
                );
                current = current
                    .parent()
                    .ok_or_else(|| fail("Pfad nicht auflösbar"))?;
            }
            Err(_) => return Err(fail("Pfad nicht auflösbar")),
        }
    }
}
fn has_marker(path: &Path) -> bool {
    path.ancestors().any(|p| {
        let legacy = p.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
            let s = s.to_ascii_lowercase();
            s == "eisplanet-sandbox" || s.starts_with("eisplanet-sandbox-")
        });
        legacy
            || [ROOT_MARKER, CLAIM]
                .iter()
                .any(|name| fs::symlink_metadata(p.join(name)).is_ok())
    })
}
fn reject_official_marked(path: &Path) -> Result<(), String> {
    if has_marker(path) || canonical_missing(path).is_ok_and(|p| has_marker(&p)) {
        Err("Testspielstand/Testprofil kann nicht in einer regulären Runde benutzt werden.".into())
    } else {
        Ok(())
    }
}
fn read_small(path: &Path, max: u64) -> Result<String, String> {
    regular(path)?;
    let mut f = File::open(path).map_err(|_| fail("Markierung nicht lesbar"))?;
    if f.metadata()
        .map_err(|_| fail("Markierung nicht prüfbar"))?
        .len()
        > max
    {
        return Err(fail("Markierung zu groß"));
    }
    let mut s = String::new();
    f.read_to_string(&mut s)
        .map_err(|_| fail("Markierung nicht lesbar"))?;
    Ok(s)
}
#[derive(Clone, Debug)]
struct Marker {
    mode: Mode,
    id: String,
}
impl Marker {
    fn parse(raw: &str) -> Result<Self, String> {
        let mut l = raw.lines();
        if l.next() != Some(ROOT_HEADER) {
            return Err(fail("zentrale Testweltmarkierung fehlt/ist ungültig"));
        }
        let mode = l
            .next()
            .and_then(|s| s.strip_prefix("kind="))
            .and_then(Mode::parse)
            .ok_or_else(|| fail("unbekannte Testweltart"))?;
        let id = l
            .next()
            .and_then(|s| s.strip_prefix("id="))
            .filter(|s| {
                s.len() == 32
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .ok_or_else(|| fail("ungültige Testweltkennung"))?;
        if l.next().is_some() {
            return Err(fail("zusätzliche Markierungsdaten"));
        }
        Ok(Self {
            mode,
            id: id.into(),
        })
    }
    fn claim(&self) -> String {
        format!("{CLAIM_HEADER}\nkind={}\nid={}\n", self.mode.key(), self.id)
    }
}
fn protected_root(s: &Startup, root: &Path) -> Result<(), String> {
    let home = s
        .home()
        .ok_or_else(|| fail("persönliches Basisverzeichnis nicht prüfbar"))?;
    let home = canonical_missing(&home)?;
    if home.starts_with(root) {
        return Err(fail(
            "Testordner darf nicht persönliches Basisverzeichnis enthalten",
        ));
    }
    let bases: Vec<_> = if cfg!(windows) {
        vec![home.join("AppData/Local"), home.join("AppData/Roaming")]
    } else {
        vec![home.join(".local/share"), home.join(".config")]
    };
    for base in bases {
        let b = canonical_missing(&base)?;
        if b.starts_with(root) {
            return Err(fail(
                "Testordner darf nicht normales Datenverzeichnis enthalten",
            ));
        }
        for name in ["Eisplanet", "Eisplanet-Sandbox"] {
            let p = canonical_missing(&base.join(name))?;
            if p.starts_with(root) || root.starts_with(&p) {
                return Err(fail(
                    "Testordner überschneidet normalen oder historischen Spielerdatenpfad",
                ));
            }
        }
    }
    Ok(())
}
const SPECIAL_MARKERS: &[&str] = &[
    "E155-ISOLATED-REVIEW",
    "E111-ISOLATED-REVIEW",
    "e191-review.marker",
    "E226-ISOLATED-REVIEW",
];
/// A fresh foreign-language proof is explicitly seeded, not copied from a
/// personal profile. Match the same narrow native E237 runner envelope before
/// the normal Preferences reader is permitted to open its two-key fixture.
/// All generic review, demo and sandbox startup rules remain unchanged.
fn e237_english_seed(s: &Startup, mode: Mode, root: &Path, profile: &Path) -> bool {
    const FLAG: &str = "EISPLANET_REVIEW_E237_NAVIGATION";
    const COMMIT: &str = "EISPLANET_REVIEW_E237_COMMIT";
    mode == Mode::Review
        && s.get(FLAG).is_some_and(|v| v == "1")
        && s.get(COMMIT).is_some_and(|v| v == env!("EISPLANET_SOURCE_COMMIT"))
        && s.get("EISPLANET_VOLUME").is_some_and(|v| v == "1")
        && s.get("EISPLANET_REVIEW_SIZE").is_some_and(|v| v == "1280x720" || v == "2560x1080")
        && s.effective_args().is_empty()
        && s.env.keys().all(|k| {
            !(k.starts_with("EISPLANET_") || k.starts_with("LUNEX_"))
                || matches!(k.as_str(), FLAG | COMMIT | ROOT_ENV | "EISPLANET_REVIEW_SIZE" | "EISPLANET_VOLUME")
        })
        && root.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("e237-native-"))
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)))
        && profile == root.join("profile")
        && ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"].into_iter()
            .all(|key| s.get(key).is_some_and(|v| Path::new(v) == profile))
}
fn game_dir(profile: &Path, claimed: bool, mode: Mode, e237_english: bool) -> Result<(), String> {
    let dir = profile.join("Eisplanet");
    if absent(&dir) {
        return Ok(());
    }
    local_dir(&dir)?;
    for e in fs::read_dir(&dir).map_err(|_| fail("Testspielprofil nicht lesbar"))? {
        let e = e.map_err(|_| fail("Testspielprofil nicht lesbar"))?;
        let path = e.path();
        let name = e.file_name();
        if name == "einstellungen.toml" {
            regular(&path)?;
            if !claimed {
                let txt = read_small(&path, 1024)?;
                // New runners may seed ONLY the optional process-local mute,
                // except the exact two-line E237 native English Review fixture.
                // No arbitrary language, other key, whitespace or metadata.
                if e237_english && txt == "master = 0.0\nlanguage = \"en\"" {
                    continue;
                }
                let v: toml::Value = toml::from_str(&txt)
                    .map_err(|_| fail("kein frischer Testlautstärke-Preset"))?;
                let t = v
                    .as_table()
                    .ok_or_else(|| fail("kein frischer Testlautstärke-Preset"))?;
                if t.len() != 1
                    || !t
                        .get("master")
                        .is_some_and(|x| x.as_float() == Some(0.) || x.as_integer() == Some(0))
                {
                    return Err(fail(
                        "bereits vorhandene persönliche Einstellungen im neuen Testprofil",
                    ));
                }
            }
        } else if name == "spielstand.eis" && claimed && mode == Mode::Sandbox {
            regular(&path)?;
            let mut f = File::open(&path).map_err(|_| fail("Sandbox-Spielstand nicht lesbar"))?;
            let mut magic = [0; 8];
            f.read_exact(&mut magic)
                .map_err(|_| fail("Sandbox-Spielstandkopf nicht lesbar"))?;
            if &magic != crate::save::depth::TEST_SAVE_MAGIC {
                return Err(fail(
                    "Sandbox akzeptiert nur gekennzeichnete Testspielstände",
                ));
            }
        } else {
            return Err(fail(
                "nicht frischer oder unerwarteter Spielstand im Testprofil",
            ));
        }
    }
    Ok(())
}
#[derive(Debug)]
struct Permit {
    context: Context,
    marker: Marker,
    needs_claim: bool,
}
fn preflight(s: &Startup) -> Result<Option<Permit>, String> {
    let marked = s.get(ROOT_ENV);
    let demo = s.demo();
    let review = s.review();
    let Some(raw_root) = marked else {
        if demo || review {
            return Err(fail(
                "Review/Demo benötigt explizit EISPLANET_TEST_WORLD und markierte frische Testwelt",
            ));
        }
        if let Some(data) = s.data_root() {
            reject_official_marked(&data)?;
        }
        return Ok(None);
    };
    let root = PathBuf::from(raw_root);
    let canonical_root = local_dir(&root)?;
    protected_root(s, &canonical_root)?;
    let marker = Marker::parse(&read_small(&root.join(ROOT_MARKER), 256)?)?;
    if (demo && marker.mode != Mode::Demo)
        || (marker.mode == Mode::Sandbox && review)
        || (marker.mode == Mode::Demo && !demo)
    {
        return Err(fail(
            "Testweltart passt nicht zur ausdrücklich angeforderten Ausführung",
        ));
    }
    let profile = s
        .data_root()
        .ok_or_else(|| fail("explizites isoliertes Datenprofil fehlt"))?;
    let ctx = Context {
        mode: marker.mode,
        root: Some(root.clone()),
        profile: Some(profile.clone()),
        canonical_root: Some(canonical_root),
    };
    local_dir(&profile)?;
    ctx.contained(&profile, false)?;
    for key in ["APPDATA", "XDG_DATA_HOME"] {
        if let Some(value) = s.get(key) {
            let path = PathBuf::from(value);
            local_dir(&path)?;
            ctx.contained(&path, false)?;
        }
    }
    let claim_path = profile.join(CLAIM);
    let claimed = !absent(&claim_path);
    if claimed && read_small(&claim_path, 256)? != marker.claim() {
        return Err(fail("Testprofil gehört zu anderem Lauf"));
    }
    // Fresh first-use profile, not an arbitrary existing copied personal profile.
    for entry in fs::read_dir(&profile).map_err(|_| fail("Testprofil nicht lesbar"))? {
        let e = entry.map_err(|_| fail("Testprofil nicht lesbar"))?;
        let name = e.file_name();
        let p = e.path();
        let n = name
            .to_str()
            .ok_or_else(|| fail("Testprofilname nicht prüfbar"))?;
        if n == "Eisplanet" {
            game_dir(&profile, claimed, marker.mode, e237_english_seed(s, marker.mode, &root, &profile))?;
        } else if SPECIAL_MARKERS.contains(&n) || n == CLAIM || (claimed && n == LOCK) {
            regular(&p)?;
        } else if claimed {
            no_links(&p)?;
        } else {
            return Err(fail("erstes Testprofil enthält bereits fremde Dateien"));
        }
    }
    // Validate every actual file/directory override used by current core fixtures
    // before the renderer, output writer or save subsystem can touch it.
    for key in [
        "EISPLANET_REVIEW_PNG",
        "EISPLANET_REVIEW_SEQUENCE",
        "EISPLANET_REVIEW_INVITE_FILE",
        "EISPLANET_REVIEW_AUDIO_READY",
        "EISPLANET_E98_PAIR_RAY_FILE",
        "EISPLANET_E191_REVIEW_PROFILE",
        "EISPLANET_E191_REVIEW_PROOF",
        "EISPLANET_MIDGAME_REVIEW_DIR",
        "EISPLANET_E96_REVIEW_DIR",
    ] {
        if let Some(path) = s.get(key) {
            let p = PathBuf::from(path);
            ctx.contained(&p, false)?;
            if key == "EISPLANET_REVIEW_PNG" && !absent(&p) {
                return Err(fail("Review-PNG muss neu sein"));
            }
        }
    }
    if let Some(pair) = s.get("EISPLANET_GROVE_PAIR_ROOT") {
        let p = PathBuf::from(pair);
        local_dir(&p)?;
        ctx.contained(&p, true)?;
    }
    let args = s.effective_args();
    for (i, arg) in args.iter().enumerate() {
        if arg == "--load-save" || arg == "--save-and-exit" {
            let path = args
                .get(i + 1)
                .ok_or_else(|| fail("Testspielstandpfad fehlt"))?;
            ctx.check_save_path(Path::new(path), arg == "--save-and-exit")?;
        } else if arg == "--join" {
            if args
                .get(i + 1)
                .and_then(|x| x.to_str())
                .is_none_or(|x| !loopback_only_address(x))
            {
                return Err(fail("Test-Koop nur explizites 127.0.0.1 mit Port"));
            }
        }
    }
    Ok(Some(Permit {
        context: ctx,
        marker,
        needs_claim: !claimed,
    }))
}
fn acquire(p: &Permit) -> Result<File, String> {
    let profile = p
        .context
        .data_root()
        .ok_or_else(|| fail("Testprofil fehlt"))?;
    if p.needs_claim {
        let path = profile.join(CLAIM);
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|_| fail("Testprofil bereits beansprucht"))?;
        f.write_all(p.marker.claim().as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|_| fail("Testprofilmarkierung nicht schreibbar"))?;
    }
    let path = profile.join(LOCK);
    if !absent(&path) {
        regular(&path)?;
    }
    let lease = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| fail("Testprofil-Lease nicht verfügbar"))?;
    lease
        .try_lock()
        .map_err(|_| fail("Testprofil ist bereits in einem anderen Prozess geöffnet"))?;
    Ok(lease)
}
/// Main must call this FIRST, before balancing/preferences/save preview,
/// network or any plugin registration. No test mode inferred from a balance.
pub fn bootstrap() -> Result<Context, String> {
    let permit = preflight(&Startup::current())?;
    let ctx = if let Some(permit) = permit {
        let lease = acquire(&permit)?;
        PROFILE_LEASE
            .set(lease)
            .map_err(|_| fail("Testprofil bereits initialisiert"))?;
        permit.context
    } else {
        Context::NORMAL
    };
    ACTIVE
        .set(ctx.clone())
        .map_err(|_| fail("Startmodus bereits initialisiert"))?;
    Ok(ctx)
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static ID: AtomicU64 = AtomicU64::new(0);
    pub struct Fixture {
        pub dir: PathBuf,
        pub root: PathBuf,
        pub profile: PathBuf,
        startup: Startup,
    }
    impl Fixture {
        pub fn new(mode: Mode) -> Self {
            let base = std::env::temp_dir().join(format!(
                "eisplanet-e234-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&base).unwrap();
            // Canonical Windows paths use an extended local prefix. Tests cover
            // the same prefix that a real Windows runner may pass.
            let dir = base.canonicalize().unwrap();
            let home = dir.join("simulated-user");
            let root = dir.join("test-run");
            let profile = root.join("profile");
            fs::create_dir_all(&profile).unwrap();
            fs::create_dir(&home).unwrap();
            fs::write(
                root.join(ROOT_MARKER),
                format!(
                    "{ROOT_HEADER}\nkind={}\nid=0123456789abcdef0123456789abcdef\n",
                    mode.key()
                ),
            )
            .unwrap();
            let mut startup = Startup::default();
            startup.env.insert(
                if cfg!(windows) { "USERPROFILE" } else { "HOME" }.into(),
                home.into_os_string(),
            );
            startup
                .env
                .insert(ROOT_ENV.into(), root.clone().into_os_string());
            for k in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
                startup
                    .env
                    .insert(k.into(), profile.clone().into_os_string());
            }
            if mode == Mode::Demo {
                startup.args.push("--demo".into());
            }
            Self {
                dir,
                root,
                profile,
                startup,
            }
        }
        pub fn context(&self) -> Context {
            preflight(&self.startup).unwrap().unwrap().context
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            // Exactly the unique directory created by this fixture, never a
            // caller-supplied path, user profile or preexisting directory.
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
    #[test]
    fn normal_unchanged_review_requires_marker_and_new_local_profile() {
        let mut f = Fixture::new(Mode::Review);
        f.startup.env.remove(ROOT_ENV);
        for k in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
            f.startup
                .env
                .insert(k.into(), f.dir.join("normal-profile").into_os_string());
        }
        f.startup.args = vec!["--solo".into(), "--volume".into()];
        assert!(preflight(&f.startup).unwrap().is_none());
        f.startup
            .env
            .insert("EISPLANET_REVIEW_CASE".into(), "volume:grove".into());
        assert!(preflight(&f.startup).is_err());
        f.startup.env.remove("EISPLANET_REVIEW_CASE");
        f.startup.args.push("--demo".into());
        assert!(preflight(&f.startup).is_err());
        f.startup.args.pop();
        f.startup
            .env
            .insert(ROOT_ENV.into(), f.root.clone().into_os_string());
        assert!(preflight(&f.startup).is_err());
        assert!(!f.profile.join(CLAIM).exists());
    }
    #[test]
    fn rejects_nonfresh_linked_or_outside_profile_before_claim() {
        let mut f = Fixture::new(Mode::Review);
        let game = f.profile.join("Eisplanet");
        fs::create_dir(&game).unwrap();
        let sentinel = f.dir.join("personal-data");
        fs::write(&sentinel, b"untouched").unwrap();
        fs::hard_link(&sentinel, game.join("einstellungen.toml")).unwrap();
        assert!(preflight(&f.startup).is_err());
        fs::remove_file(game.join("einstellungen.toml")).unwrap();
        assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
        fs::write(game.join("einstellungen.toml"), b"master = 0.6").unwrap();
        assert!(preflight(&f.startup).is_err());
        fs::write(game.join("einstellungen.toml"), b"master = 0.0").unwrap();
        fs::write(game.join("spielstand.eis"), b"EISPLAN1sentinel").unwrap();
        assert!(preflight(&f.startup).is_err());
        fs::remove_file(game.join("spielstand.eis")).unwrap();
        f.startup
            .env
            .insert("APPDATA".into(), f.dir.clone().into_os_string());
        assert!(preflight(&f.startup).is_err());
        f.startup
            .env
            .insert("APPDATA".into(), f.profile.clone().into_os_string());
        f.startup.env.insert(
            "EISPLANET_REVIEW_PNG".into(),
            f.dir.join("outside.png").into_os_string(),
        );
        assert!(preflight(&f.startup).is_err());
        f.startup.env.remove("EISPLANET_REVIEW_PNG");
        f.startup.env.insert(
            "EISPLANET_MIDGAME_REVIEW_DIR".into(),
            f.dir.clone().into_os_string(),
        );
        assert!(preflight(&f.startup).is_err());
        f.startup.env.remove("EISPLANET_MIDGAME_REVIEW_DIR");
        assert!(
            f.context()
                .check_save_path(&f.root.join("midgame.eisplanet"), true)
                .is_ok()
        );
        f.startup.args = vec![
            "--load-save".into(),
            f.dir.join("official.eis").into_os_string(),
        ];
        assert!(preflight(&f.startup).is_err());
        assert!(!f.profile.join(CLAIM).exists());
        f.startup.args.clear();
        assert!(preflight(&f.startup).is_ok());
    }
    #[test]
    fn e237_exact_english_review_seed_never_admits_general_or_personal_settings() {
        let mut f = Fixture::new(Mode::Review);
        // Use the exact marked, new runner basename and matching all-profile
        // roots; do not mutate a real personal or process-global environment.
        let root = f.dir.join("e237-native-unit-test");
        fs::rename(&f.root, &root).unwrap();
        f.root = root;
        f.profile = f.root.join("profile");
        f.startup.env.insert(ROOT_ENV.into(), f.root.clone().into_os_string());
        for key in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
            f.startup.env.insert(key.into(), f.profile.clone().into_os_string());
        }
        let game = f.profile.join("Eisplanet");
        fs::create_dir(&game).unwrap();
        let prefs = game.join("einstellungen.toml");
        let exact = b"master = 0.0\nlanguage = \"en\"";
        fs::write(&prefs, exact).unwrap();
        assert!(preflight(&f.startup).is_err());
        f.startup.env.insert("EISPLANET_REVIEW_E237_NAVIGATION".into(), "1".into());
        f.startup.env.insert("EISPLANET_REVIEW_E237_COMMIT".into(), env!("EISPLANET_SOURCE_COMMIT").into());
        f.startup.env.insert("EISPLANET_REVIEW_SIZE".into(), "2560x1080".into());
        f.startup.env.insert("EISPLANET_VOLUME".into(), "1".into());
        assert!(preflight(&f.startup).is_ok());
        assert!(!f.profile.join(CLAIM).exists());
        for wrong in [
            b"master = 0.0\nlanguage = \"de\"".as_slice(),
            b"master = 0.0\nlanguage = \"en\"\nmouse = 0.7".as_slice(),
            b"master = 0.9\nlanguage = \"en\"".as_slice(),
            b"master = 0.0\nlanguage = \"en\"\n".as_slice(),
        ] {
            fs::write(&prefs, wrong).unwrap();
            assert!(preflight(&f.startup).is_err());
        }
        fs::write(&prefs, exact).unwrap();
        f.startup.env.insert("EISPLANET_REVIEW_E237_COMMIT".into(), "other".into());
        assert!(preflight(&f.startup).is_err());
        f.startup.env.insert("EISPLANET_REVIEW_E237_COMMIT".into(), env!("EISPLANET_SOURCE_COMMIT").into());
        f.startup.env.insert("EISPLANET_E191_REVIEW_PAIR".into(), "1".into());
        assert!(preflight(&f.startup).is_err());
        f.startup.env.remove("EISPLANET_E191_REVIEW_PAIR");
        fs::write(f.root.join(ROOT_MARKER), format!("{ROOT_HEADER}\nkind=sandbox\nid=0123456789abcdef0123456789abcdef\n")).unwrap();
        assert!(preflight(&f.startup).is_err());
        assert_eq!(fs::read(&prefs).unwrap(), exact);
    }
    #[test]
    fn preferences_rechecked_after_successful_preflight_reject_later_hardlink() {
        let f = Fixture::new(Mode::Review);
        let ctx = f.context();
        let expected = f.profile.join("Eisplanet/einstellungen.toml");
        assert!(ctx.check_preferences_path(&expected).is_ok());
        fs::create_dir(expected.parent().unwrap()).unwrap();
        let outside = f.dir.join("ordinary-preferences.toml");
        fs::write(&outside, b"master = 0.8").unwrap();
        fs::hard_link(&outside, &expected).unwrap();
        assert!(ctx.check_preferences_path(&expected).is_err());
        assert!(ctx.check_preferences_path(&outside).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"master = 0.8");
        assert!(Context::NORMAL.check_preferences_path(&outside).is_ok());
        fs::remove_file(&expected).unwrap();
        fs::write(&expected, b"master = 0.0").unwrap();
        assert!(ctx.check_preferences_path(&expected).is_ok());
    }
    #[test]
    fn real_profile_lease_restart_and_local_protocol_boundary() {
        let mut f = Fixture::new(Mode::Review);
        let p = preflight(&f.startup).unwrap().unwrap();
        let lease = acquire(&p).unwrap();
        assert!(f.profile.join(CLAIM).exists());
        let again = preflight(&f.startup).unwrap().unwrap();
        assert!(acquire(&again).is_err());
        drop(lease);
        assert!(acquire(&again).is_ok());
        assert_eq!(network_protocol_for(&Context::NORMAL, 5), 5);
        assert_eq!(network_protocol_for(&p.context, 5), 0x80000005);
        for addr in ["127.0.0.1:42", "ws://127.0.0.1:65535"] {
            assert!(loopback_only_address(addr));
        }
        for addr in [
            "127.0.0.1:0",
            "localhost:42",
            "ws://127.0.0.1:42/path",
            "192.168.0.2:42",
            "wss://127.0.0.1:42",
        ] {
            assert!(!loopback_only_address(addr));
        }
        f.startup.args = vec!["--join".into(), "192.168.0.2:42".into(), "TOKEN".into()];
        assert!(preflight(&f.startup).is_err());
    }
    #[test]
    fn profile_cannot_claim_normal_user_path_even_if_marked() {
        let mut f = Fixture::new(Mode::Review);
        let home = f.startup.home().unwrap();
        let local = if cfg!(windows) {
            home.join("AppData/Local/Eisplanet")
        } else {
            home.join(".local/share/Eisplanet")
        };
        fs::create_dir_all(&local).unwrap();
        fs::copy(f.root.join(ROOT_MARKER), local.join(ROOT_MARKER)).unwrap();
        f.startup
            .env
            .insert(ROOT_ENV.into(), local.clone().into_os_string());
        assert!(preflight(&f.startup).is_err());
        assert!(!local.join(CLAIM).exists());
    }
    #[test]
    fn sandbox_restart_only_with_test_magic_and_review_cannot_write_default_slot() {
        let f = Fixture::new(Mode::Review);
        let ctx = f.context();
        let default = ctx.default_slot().unwrap();
        assert!(ctx.check_save_path(&default, true).is_err());
        assert!(ctx.check_save_path(&default, false).is_ok());
        assert!(
            Context::NORMAL
                .check_save_path(&f.root.join("s.eis"), false)
                .is_err()
        );
        let f = Fixture::new(Mode::Sandbox);
        let p = preflight(&f.startup).unwrap().unwrap();
        let lease = acquire(&p).unwrap();
        let default = p.context.default_slot().unwrap();
        fs::create_dir(default.parent().unwrap()).unwrap();
        assert!(p.context.check_save_path(&default, true).is_ok());
        fs::write(&default, b"EISPLAN1dummy").unwrap();
        drop(lease);
        assert!(preflight(&f.startup).is_err());
        assert!(p.context.check_save_path(&default, true).is_err());
        fs::write(&default, b"EISTEST1dummy").unwrap();
        assert!(preflight(&f.startup).is_ok());
    }
}
