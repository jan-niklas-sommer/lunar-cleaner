//! E198 opt-in extension of the existing E187 local report. This module
//! never obtains a screenshot or writes/sends a report by itself. The E187
//! revision, certified capture ticket, review and atomic local exporter remain
//! the single authority. Location is the actual camera in body-space metres,
//! not a gameplay teleport, save or network identity.
use crate::{
    balancing::strata::{WorldProfile, WorldSeed},
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, Role, SnapshotEpoch, types::HexId},
    studio::report::{CaptureTicket, sanitize_steps},
    test_world::{Mode, for_world},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    net::{IpAddr, SocketAddr},
};

pub const FILE_NAME: &str = "fundort.toml";
const SCHEMA: u32 = 1;
const MAX_PAYLOAD_BYTES: usize = 16 * 1024;
const MAX_TEXT_INPUT_BYTES: usize = 4096;
const MAX_IMAGE_SIDE: u32 = 4096;
const NORMALIZED_PIXELS: u16 = 10_000;
/// Camera-only clearance in an altered review landscape. No effect on player
/// support, collision, economy or the volume simulation.
const REVIEW_CLEARANCE_M: f64 = 1.5;
const REDACTED: &str = "[Vertraulicher Inhalt entfernt]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackError {
    NoWorld,
    InvalidProfile,
    WrongSeed,
    WrongProfile,
    InvalidLocation,
    StaleLocation,
    TextTooLarge,
    InvalidPayload,
    InvalidAnnotation,
    ImageNotApproved,
    NotIsolatedReview,
    NotOfflineSolo,
    NotReviewFlyMenu,
    Cancelled,
    UnsafeCamera,
    StaleJump,
}
impl FeedbackError {
    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::NoWorld => (
                "Keine aktive Volumenwelt verfügbar.",
                "No active volume world available.",
            ),
            Self::InvalidProfile => ("Weltprofil ist nicht gültig.", "World profile is invalid."),
            Self::WrongSeed => (
                "Falscher Planeten-Seed. Passende Testwelt öffnen.",
                "Wrong planet seed. Open the matching test world.",
            ),
            Self::WrongProfile => (
                "Seed stimmt, Weltprofil jedoch nicht. Passende Testkopie öffnen.",
                "Seed matches, but world profile differs. Open the matching test copy.",
            ),
            Self::InvalidLocation => ("Fundort ist nicht gültig.", "Location is invalid."),
            Self::StaleLocation => (
                "Ansicht/Welt wurde gewechselt; Fundort neu auswählen.",
                "View/world changed; choose the location again.",
            ),
            Self::TextTooLarge => ("Freitext zu lang.", "Feedback text is too long."),
            Self::InvalidPayload => (
                "Fundortdatei ist ungültig oder unbekannt.",
                "Location file is invalid or unsupported.",
            ),
            Self::InvalidAnnotation => (
                "Bildmarkierung ist ungültig.",
                "Image annotation is invalid.",
            ),
            Self::ImageNotApproved => (
                "Bild fehlt oder Freigabe ist nicht mehr aktuell.",
                "Image missing or its consent is no longer current.",
            ),
            Self::NotIsolatedReview => (
                "Sprung nur in ausdrücklich markierter Review-Testkopie.",
                "Jump only in an explicitly marked review copy.",
            ),
            Self::NotOfflineSolo => (
                "Sprung ist nur im getrennten Solo-Test zulässig.",
                "Jump requires a disconnected solo test.",
            ),
            Self::NotReviewFlyMenu => (
                "Zuerst vorhandenen F9-Freiflug einschalten und Menü öffnen.",
                "Enable the existing F9 fly camera, then open the menu.",
            ),
            Self::Cancelled => (
                "Abgebrochen. Keine Änderung.",
                "Cancelled. No changes made.",
            ),
            Self::UnsafeCamera => (
                "Kamera kann nicht sicher an diese Stelle gesetzt werden.",
                "Camera cannot be placed there safely.",
            ),
            Self::StaleJump => (
                "Testwelt oder Oberfläche geändert. Sprung erneut prüfen.",
                "Test world or surface changed. Review the jump again.",
            ),
        }
    }
}
impl fmt::Display for FeedbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.labels().0)
    }
}
impl std::error::Error for FeedbackError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Visual,
    Audio,
    Controls,
    Interface,
    Progression,
    Performance,
    Coop,
    Other,
}
impl Category {
    pub const ALL: [Self; 8] = [
        Self::Visual,
        Self::Audio,
        Self::Controls,
        Self::Interface,
        Self::Progression,
        Self::Performance,
        Self::Coop,
        Self::Other,
    ];
    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Visual => ("Bild / Welt", "Visual / world"),
            Self::Audio => ("Ton", "Audio"),
            Self::Controls => ("Steuerung", "Controls"),
            Self::Interface => ("Menü / HUD", "Menu / HUD"),
            Self::Progression => ("Fortschritt", "Progression"),
            Self::Performance => ("Performance", "Performance"),
            Self::Coop => ("Koop", "Co-op"),
            Self::Other => ("Sonstiges", "Other"),
        }
    }
}

/// Reuses E187's complete whole-line filter; close the address:port and
/// account/save label gaps before handing input to that same allowlist.
/// Human approval of the preview remains required (unknown personal names or
/// arbitrary secret prose cannot be mechanically recognized).
fn sensitive_extra(line: &str) -> bool {
    let lower = line.to_lowercase();
    let marks = [
        "invite code",
        "account id",
        "account:",
        "account=",
        "konto-id",
        "kontonummer",
        "iban",
        "steam id",
        "steamid",
        "discord id",
        "discord-id",
        "user id",
        "username:",
        "benutzername:",
        "e-mail",
        "email:",
        "save file",
        "savegame",
        "save path",
        "spielstand:",
        ".eisplanet",
        ".eis ",
        "localappdata",
        "auth code",
        "joincode",
        "room code",
        "raum-code",
        "session code",
    ];
    if marks.iter().any(|m| lower.contains(m)) {
        return true;
    }
    for token in line.split(|c: char| {
        c.is_whitespace() || matches!(c, '=' | ',' | ';' | '<' | '>' | '"' | '\'' | '(' | ')')
    }) {
        let t = token.trim_matches(|c: char| matches!(c, '.' | '!' | '?'));
        let bare = t.trim_matches(|c| matches!(c, '[' | ']'));
        if t.parse::<SocketAddr>().is_ok() || bare.parse::<IpAddr>().is_ok() {
            return true;
        }
        if let Some((host, port)) = t.rsplit_once(':') {
            if port.parse::<u16>().is_ok()
                && (host.contains('.') || host.eq_ignore_ascii_case("localhost"))
            {
                return true;
            }
        }
        if bare.to_ascii_lowercase().ends_with(".eis") {
            return true;
        }
    }
    false
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedbackText {
    text: String,
    redacted: usize,
}
impl FeedbackText {
    pub fn new(entered: &str) -> Result<Self, FeedbackError> {
        if entered.len() > MAX_TEXT_INPUT_BYTES {
            return Err(FeedbackError::TextTooLarge);
        }
        let guarded = entered
            .lines()
            .map(|line| {
                if sensitive_extra(line) {
                    REDACTED
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let safe = sanitize_steps(&guarded);
        Ok(Self {
            text: safe.text(),
            redacted: safe.redacted_count(),
        })
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn redacted_count(&self) -> usize {
        self.redacted
    }
}

fn profile_digest(profile: &WorldProfile) -> Result<String, FeedbackError> {
    profile
        .validate()
        .map_err(|_| FeedbackError::InvalidProfile)?;
    let bytes = postcard::to_stdvec(profile).map_err(|_| FeedbackError::InvalidProfile)?;
    // Same deterministic canonical profile encoding and FNV-1a checksum as
    // the local save diagnostics. This is a compatibility check, not auth.
    if bytes.len() > 1024 * 1024 {
        return Err(FeedbackError::InvalidProfile);
    }
    Ok(format!("{:016x}", crate::save::depth::checksum(&bytes)))
}
fn hex_u64(s: &str) -> Option<u64> {
    if s.len() != 16
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    u64::from_str_radix(s, 16).ok()
}
fn grid_matches(profile: &WorldProfile, grid: &PlanetGrid) -> bool {
    grid.radius() == profile.radius_m
        && PlanetGrid::checked_field_count(profile.radius_m, profile.hex_ziel_m2).ok()
            == Some(grid.len())
}

/// Rendering mode is distinct from the frozen volume profile; that profile
/// already identifies ordinary versus thick-shell generator versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SurfaceVariant { DefaultVolume, SmoothVolume }
impl SurfaceVariant {
    fn current() -> Self {
        if crate::planet::smooth_surface::enabled() { Self::SmoothVolume }
        else { Self::DefaultVolume }
    }
    fn label(self) -> &'static str {
        match self { Self::DefaultVolume => "Volume / default", Self::SmoothVolume => "Volume / smooth" }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LocationBuild { version: String, commit: String }
impl LocationBuild {
    fn current() -> Option<Self> {
        crate::playtest_report::build_id().map(|b| Self { version: b.version().into(), commit: b.commit().into() })
    }
    fn valid(&self) -> bool {
        crate::studio::report::data::BuildId::new(&self.version, &self.commit).is_ok()
    }
}
/// Locale-independent TOML representation: seed and profile digest fixed
/// hex strings preserve the complete u64 range (TOML ints are signed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedbackLocation {
    seed_hex: String,
    profile_postcard_fnv1a64: String,
    generator: u32,
    field: u32,
    eye_m: [f64; 3],
    look: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface_variant: Option<SurfaceVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    report_build: Option<LocationBuild>,
}
impl FeedbackLocation {
    fn create(
        profile: &WorldProfile,
        grid: &PlanetGrid,
        eye: DVec3,
        look: DVec3,
    ) -> Result<Self, FeedbackError> {
        if !grid_matches(profile, grid) {
            return Err(FeedbackError::InvalidProfile);
        }
        let direction = eye
            .try_normalize()
            .filter(|_| eye.is_finite())
            .ok_or(FeedbackError::InvalidLocation)?;
        let look = look
            .try_normalize()
            .filter(|_| look.is_finite())
            .ok_or(FeedbackError::InvalidLocation)?;
        let result = Self {
            seed_hex: format!("{:016x}", profile.seed.0),
            profile_postcard_fnv1a64: profile_digest(profile)?,
            generator: profile.strata.generator_version.0,
            field: grid.hex_at(direction).0,
            eye_m: eye.to_array(),
            look: look.to_array(),
            surface_variant: Some(SurfaceVariant::current()),
            report_build: LocationBuild::current(),
        };
        result.validate_for(profile, grid)?;
        Ok(result)
    }
    fn valid_fields(&self) -> bool {
        let (p, l) = (self.eye(), self.direction());
        hex_u64(&self.seed_hex).is_some()
            && hex_u64(&self.profile_postcard_fnv1a64).is_some()
            && self.generator > 0
            && self.report_build.as_ref().is_none_or(LocationBuild::valid)
            && self.field < 100_000
            && p.is_finite()
            && p.length_squared().is_finite()
            && p.length() > 0.
            && p.length() <= 1.0e8
            && l.is_finite()
            && (l.length() - 1.).abs() <= 1e-8
    }
    pub fn seed(&self) -> WorldSeed {
        WorldSeed(hex_u64(&self.seed_hex).expect("validated location seed"))
    }
    pub fn profile_fingerprint(&self) -> &str {
        &self.profile_postcard_fnv1a64
    }
    pub fn field(&self) -> HexId {
        HexId(self.field)
    }
    pub fn eye(&self) -> DVec3 {
        DVec3::from_array(self.eye_m)
    }
    pub fn direction(&self) -> DVec3 {
        DVec3::from_array(self.look)
    }
    pub fn validate_for(
        &self,
        profile: &WorldProfile,
        grid: &PlanetGrid,
    ) -> Result<(), FeedbackError> {
        if !self.valid_fields() {
            return Err(FeedbackError::InvalidLocation);
        }
        if self.seed() != profile.seed {
            return Err(FeedbackError::WrongSeed);
        }
        if !grid_matches(profile, grid)
            || self.generator != profile.strata.generator_version.0
            || self.profile_postcard_fnv1a64 != profile_digest(profile)?
        {
            return Err(FeedbackError::WrongProfile);
        }
        if self.eye().length() > profile.radius_m * 64.
            || self.field as usize >= grid.len()
            || grid.hex_at(self.eye().normalize()) != self.field()
        {
            return Err(FeedbackError::InvalidLocation);
        }
        Ok(())
    }
}

/// Deliberately captured from the *single* real view when the user selects
/// location (or at report-open while paused, held as candidate, not included).
/// Entity and epoch are local draft guards and are never exported.
#[derive(Clone, Debug)]
pub struct LocationSnapshot {
    location: FeedbackLocation,
    epoch: u64,
    camera: Entity,
}
fn current_camera(world: &mut World) -> Result<Entity, FeedbackError> {
    world
        .query_filtered::<Entity, With<MainCamera>>()
        .single(world)
        .map_err(|_| FeedbackError::NoWorld)
}
impl LocationSnapshot {
    pub fn from_world(world: &mut World) -> Result<Self, FeedbackError> {
        if world.get_resource::<State<GameState>>().map(|s| *s.get()) != Some(GameState::Playing) {
            return Err(FeedbackError::NoWorld);
        }
        let camera = current_camera(world)?;
        let tr = world
            .get::<GlobalTransform>(camera)
            .ok_or(FeedbackError::NoWorld)?;
        let eye = world
            .get_resource::<WorldOrigin>()
            .ok_or(FeedbackError::NoWorld)?
            .absolute(tr.translation());
        let look = tr.forward().as_dvec3();
        let grid = world
            .get_resource::<PlanetGrid>()
            .ok_or(FeedbackError::NoWorld)?;
        let round = world
            .get_resource::<IceWorld>()
            .and_then(|i| i.volume())
            .ok_or(FeedbackError::NoWorld)?;
        let epoch = world
            .get_resource::<SnapshotEpoch>()
            .ok_or(FeedbackError::NoWorld)?
            .0;
        Ok(Self {
            location: FeedbackLocation::create(&round.profile, grid, eye, look)?,
            epoch,
            camera,
        })
    }
    pub fn location(&self) -> &FeedbackLocation {
        &self.location
    }
    pub fn still_current(&self, world: &mut World) -> bool {
        world
            .get_resource::<State<GameState>>()
            .is_some_and(|s| *s.get() == GameState::Playing)
            && world
                .get_resource::<SnapshotEpoch>()
                .is_some_and(|s| s.0 == self.epoch)
            && current_camera(world).ok() == Some(self.camera)
            && world
                .get_resource::<PlanetGrid>()
                .zip(world.get_resource::<IceWorld>().and_then(|i| i.volume()))
                .is_some_and(|(g, v)| self.location.validate_for(&v.profile, g).is_ok())
    }
}

/// One bounded box drawn over the optional, separately approved image. Uses
/// normalized fixed-point coordinates so the same marker follows the preview
/// at every DPI/resolution. No free-form image bytes or file paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnotationRect {
    left: u16,
    top: u16,
    right: u16,
    bottom: u16,
}
impl AnnotationRect {
    pub fn new(left: u16, top: u16, right: u16, bottom: u16) -> Result<Self, FeedbackError> {
        let a = Self {
            left,
            top,
            right,
            bottom,
        };
        if !a.valid() {
            return Err(FeedbackError::InvalidAnnotation);
        }
        Ok(a)
    }
    pub(crate) fn fixed(self) -> [u16; 4] {
        [self.left, self.top, self.right, self.bottom]
    }
    pub fn normalized(self) -> [f32; 4] {
        [self.left, self.top, self.right, self.bottom]
            .map(|v| f32::from(v) / f32::from(NORMALIZED_PIXELS))
    }
    fn valid(self) -> bool {
        self.right <= NORMALIZED_PIXELS
            && self.bottom <= NORMALIZED_PIXELS
            && self.left < self.right
            && self.top < self.bottom
            && self.right - self.left >= 200
            && self.bottom - self.top >= 200
    }
    fn paint(self, width: u32, height: u32, rgb: &mut [u8]) -> Result<(), FeedbackError> {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(3));
        if !self.valid()
            || !(16..=MAX_IMAGE_SIDE).contains(&width)
            || !(16..=MAX_IMAGE_SIDE).contains(&height)
            || len != Some(rgb.len())
        {
            return Err(FeedbackError::InvalidAnnotation);
        }
        let to_pixel = |n: u16, size: u32| {
            ((u64::from(n) * u64::from(size - 1)) / u64::from(NORMALIZED_PIXELS)) as u32
        };
        let (l, r, t, b) = (
            to_pixel(self.left, width),
            to_pixel(self.right, width),
            to_pixel(self.top, height),
            to_pixel(self.bottom, height),
        );
        if r <= l || b <= t {
            return Err(FeedbackError::InvalidAnnotation);
        }
        let thick = (width.min(height) / 360).clamp(1, 5);
        for y in t..=b {
            for x in l..=r {
                let distance = (x - l).min(r - x).min(y - t).min(b - y);
                let color = if distance < thick {
                    [0x17, 0x3d, 0x42]
                } else if distance < thick * 2 {
                    [0xf5, 0xb2, 0x72]
                } else {
                    continue;
                };
                let i = (y as usize * width as usize + x as usize) * 3;
                rgb[i..i + 3].copy_from_slice(&color);
            }
        }
        Ok(())
    }
}

/// Only deliberately selected fields reach this portable structure; schema
/// contains no user paths, account, network or save payloads. No default
/// fields are introduced into an ordinary E187 report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedbackFile {
    schema: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<Category>,
    #[serde(skip_serializing_if = "Option::is_none")]
    free_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<FeedbackLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    annotation: Option<AnnotationRect>,
}
impl FeedbackFile {
    fn selected(&self) -> bool {
        self.category.is_some()
            || self.free_text.is_some()
            || self.location.is_some()
            || self.annotation.is_some()
    }
    fn valid(&self) -> bool {
        self.schema == SCHEMA
            && self.selected()
            && self
                .location
                .as_ref()
                .is_none_or(FeedbackLocation::valid_fields)
            && self.annotation.is_none_or(AnnotationRect::valid)
            && self
                .free_text
                .as_ref()
                .is_none_or(|s| !s.is_empty() && FeedbackText::new(s).is_ok_and(|t| t.text == *s))
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, FeedbackError> {
        if bytes.is_empty() || bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(FeedbackError::InvalidPayload);
        }
        let s = std::str::from_utf8(bytes).map_err(|_| FeedbackError::InvalidPayload)?;
        let result: Self = toml::from_str(s).map_err(|_| FeedbackError::InvalidPayload)?;
        if !result.valid() {
            return Err(FeedbackError::InvalidPayload);
        }
        Ok(result)
    }
    fn encode(&self) -> Result<Vec<u8>, FeedbackError> {
        if !self.valid() {
            return Err(FeedbackError::InvalidPayload);
        }
        let bytes = toml::to_string(self)
            .map_err(|_| FeedbackError::InvalidPayload)?
            .into_bytes();
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(FeedbackError::InvalidPayload);
        }
        Ok(bytes)
    }
    pub fn location(&self) -> Option<&FeedbackLocation> {
        self.location.as_ref()
    }
    pub fn category(&self) -> Option<Category> {
        self.category
    }
    pub fn free_text(&self) -> Option<&str> {
        self.free_text.as_deref()
    }
    pub fn annotation(&self) -> Option<AnnotationRect> {
        self.annotation
    }
}

#[derive(Clone, Debug, Default)]
pub struct FeedbackDraft {
    category: Option<Category>,
    text: Option<FeedbackText>,
    location: Option<LocationSnapshot>,
    annotation: Option<(CaptureTicket, AnnotationRect)>,
}
impl FeedbackDraft {
    // The host must call the original ReportSession.touch() on every deliberate
    // edit/selection, to revoke old review confirmation exactly like E187.
    pub fn set_category(&mut self, category: Option<Category>) {
        self.category = category;
    }
    pub fn set_text(&mut self, entered: &str) -> Result<(), FeedbackError> {
        let safe = FeedbackText::new(entered)?;
        self.text = (!safe.text.is_empty()).then_some(safe);
        Ok(())
    }
    pub fn set_location(&mut self, point: Option<LocationSnapshot>) {
        self.location = point;
    }
    pub fn set_annotation(
        &mut self,
        approved: Option<CaptureTicket>,
        rect: Option<AnnotationRect>,
    ) -> Result<(), FeedbackError> {
        self.annotation = match rect {
            None => None,
            Some(a) if a.valid() => Some((approved.ok_or(FeedbackError::ImageNotApproved)?, a)),
            Some(_) => return Err(FeedbackError::InvalidAnnotation),
        };
        Ok(())
    }
    pub fn clear_annotation(&mut self) {
        self.annotation = None;
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn category(&self) -> Option<Category> {
        self.category
    }
    pub fn text(&self) -> Option<&FeedbackText> {
        self.text.as_ref()
    }
    pub fn location(&self) -> Option<&LocationSnapshot> {
        self.location.as_ref()
    }
    pub fn annotation(&self, approved: Option<CaptureTicket>) -> Option<AnnotationRect> {
        self.annotation
            .filter(|(t, _)| Some(*t) == approved)
            .map(|(_, a)| a)
    }
    pub fn prepare(
        &self,
        approved: Option<CaptureTicket>,
    ) -> Result<Option<FeedbackPlan>, FeedbackError> {
        if let Some((t, _)) = self.annotation {
            if Some(t) != approved {
                return Err(FeedbackError::ImageNotApproved);
            }
        }
        let file = FeedbackFile {
            schema: SCHEMA,
            category: self.category,
            free_text: self.text.as_ref().map(|s| s.text.clone()),
            location: self.location.as_ref().map(|l| l.location.clone()),
            annotation: self.annotation.map(|(_, a)| a),
        };
        if !file.selected() {
            return Ok(None);
        }
        let bytes = file.encode()?;
        Ok(Some(FeedbackPlan {
            file,
            bytes,
            annotation_ticket: self.annotation.map(|(t, _)| t),
        }))
    }
}
#[derive(Debug)]
pub struct FeedbackPlan {
    file: FeedbackFile,
    bytes: Vec<u8>,
    annotation_ticket: Option<CaptureTicket>,
}
impl FeedbackPlan {
    pub fn file(&self) -> &FeedbackFile {
        &self.file
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn preview_rows(&self, english: bool) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if let Some(c) = self.file.category {
            let (de, en) = c.labels();
            rows.push((
                if english { "Category" } else { "Kategorie" },
                if english { en } else { de }.into(),
            ));
        }
        if let Some(t) = &self.file.free_text {
            let display = if english {
                t.lines()
                    .map(|line| {
                        if line == REDACTED {
                            "[Sensitive content removed]"
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                t.clone()
            };
            rows.push((if english { "Feedback" } else { "Freitext" }, display));
        }
        if let Some(l) = &self.file.location {
            rows.push(("Seed", format!("{} (0x{})", l.seed().0, l.seed_hex)));
            rows.push(("Generator", l.generator.to_string()));
            rows.push((
                if english {
                    "World profile"
                } else {
                    "Weltprofil"
                },
                l.profile_fingerprint().into(),
            ));
            rows.push((
                if english { "Field" } else { "Feld" },
                l.field().0.to_string(),
            ));
            rows.push((
                if english {
                    "Absolute camera (m)"
                } else {
                    "Absolute Kamera (m)"
                },
                format!("{}, {}, {}", l.eye_m[0], l.eye_m[1], l.eye_m[2]),
            ));
            rows.push((
                if english {
                    "Look direction"
                } else {
                    "Blickrichtung"
                },
                format!("{}, {}, {}", l.look[0], l.look[1], l.look[2]),
            ));
        }
        if let Some(a) = self.file.annotation {
            rows.push((
                if english {
                    "Approved image marker"
                } else {
                    "Freigegebene Bildmarkierung"
                },
                format!("{:?}", a.normalized()),
            ));
        }
        rows
    }
    /// Call on the same captured image's RGB8 COPY in the original E187 image
    /// writer/preview, after its separate image consent gate. None is a strict
    /// no-op (byte-identical original pixels; no new image created).
    pub fn paint_approved_rgb8(
        &self,
        ticket: Option<CaptureTicket>,
        width: u32,
        height: u32,
        rgb: &mut [u8],
    ) -> Result<bool, FeedbackError> {
        let Some(a) = self.file.annotation else {
            return Ok(false);
        };
        if ticket.is_none() || ticket != self.annotation_ticket {
            return Err(FeedbackError::ImageNotApproved);
        }
        a.paint(width, height, rgb)?;
        Ok(true)
    }
}

/// Runtime-only, single-use reviewed destination. No file contains permission
/// to move the camera. Opening/importing a file never calls confirm_jump.
#[derive(Debug)]
pub struct JumpPreview {
    location: FeedbackLocation,
    epoch: u64,
    camera: Entity,
    target: DVec3,
}
impl JumpPreview {
    pub fn requested_eye(&self) -> DVec3 {
        self.location.eye()
    }
    pub fn destination_eye(&self) -> DVec3 {
        self.target
    }
    pub fn lifted_for_current_ice(&self) -> bool {
        self.target.distance(self.location.eye()) > 1e-6
    }
    /// A location report never contains the terrain snapshot. Even matching
    /// profile/seed/build is a point reference only, not a reconstruction.
    pub fn surface_context(&self) -> String {
        format!("{} → {}", self.location.surface_variant.map_or("unknown", SurfaceVariant::label), SurfaceVariant::current().label())
    }
    pub fn build_context(&self) -> String {
        let short = |b: &LocationBuild| format!("{} / {}", b.version, &b.commit[..8]);
        let old = self.location.report_build.as_ref().map(&short).unwrap_or_else(|| "unknown".into());
        let current = LocationBuild::current().as_ref().map(&short).unwrap_or_else(|| "unknown".into());
        format!("{old} → {current}")
    }
}
fn jump_gate(world: &mut World) -> Result<(Entity, u64), FeedbackError> {
    let context = for_world(world);
    if context.mode() != Mode::Review || context.root().is_none() {
        return Err(FeedbackError::NotIsolatedReview);
    }
    if world.get_resource::<Role>() != Some(&Role::Solo)
        || world.get_resource::<NetStatus>() != Some(&NetStatus::Offline)
    {
        return Err(FeedbackError::NotOfflineSolo);
    }
    if world.get_resource::<State<GameState>>().map(|s| *s.get()) != Some(GameState::Playing)
        || world.get_resource::<CameraMode>() != Some(&CameraMode::Fly)
        || world.get_resource::<InputMode>() != Some(&InputMode::Menu)
    {
        return Err(FeedbackError::NotReviewFlyMenu);
    }
    let camera = current_camera(world)?;
    if world.get::<ChildOf>(camera).is_some()
        || world.get::<Transform>(camera).is_none()
        || world.get_resource::<WorldOrigin>().is_none()
    {
        return Err(FeedbackError::UnsafeCamera);
    }
    Ok((
        camera,
        world
            .get_resource::<SnapshotEpoch>()
            .ok_or(FeedbackError::NoWorld)?
            .0,
    ))
}
pub(crate) fn jump_available(world: &mut World) -> bool {
    jump_gate(world).is_ok()
}
pub fn prepare_jump(
    world: &mut World,
    location: &FeedbackLocation,
) -> Result<JumpPreview, FeedbackError> {
    let (camera, epoch) = jump_gate(world)?;
    let grid = world
        .get_resource::<PlanetGrid>()
        .ok_or(FeedbackError::NoWorld)?;
    let v = world
        .get_resource::<IceWorld>()
        .and_then(|i| i.volume())
        .ok_or(FeedbackError::NoWorld)?;
    location.validate_for(&v.profile, grid)?;
    let p = location.eye();
    let radial = p.normalize();
    // Different thaw progress is expected in a fresh matching test copy. Do
    // not silently position a camera inside the still-present ice: show the
    // original location AND the proposed changed altitude before confirmation.
    let outer = v
        .outer_radius(grid, radial)
        .filter(|r| r.is_finite() && *r > 0.)
        .ok_or(FeedbackError::UnsafeCamera)?;
    let target = if p.length() < outer + REVIEW_CLEARANCE_M {
        radial * (outer + REVIEW_CLEARANCE_M)
    } else {
        p
    };
    if !target.is_finite() || target.length() > 1.0e8 {
        return Err(FeedbackError::UnsafeCamera);
    }
    Ok(JumpPreview {
        location: location.clone(),
        epoch,
        camera,
        target,
    })
}
pub fn confirm_jump(
    world: &mut World,
    preview: JumpPreview,
    confirmed: bool,
) -> Result<(), FeedbackError> {
    if !confirmed {
        return Err(FeedbackError::Cancelled);
    }
    let now = prepare_jump(world, &preview.location)?;
    if now.epoch != preview.epoch
        || now.camera != preview.camera
        || now.target.distance(preview.target) > 1e-6
    {
        return Err(FeedbackError::StaleJump);
    }
    let origin = world.resource::<WorldOrigin>().0;
    let trans = (now.target - origin).as_vec3();
    if !trans.is_finite() || !origin.is_finite() {
        return Err(FeedbackError::UnsafeCamera);
    }
    let look = now.location.direction();
    let radial = now.target.normalize();
    let up = if radial.dot(look).abs() > 0.999 {
        radial.any_orthonormal_vector()
    } else {
        radial
    };
    let mut tr = world
        .get_mut::<Transform>(now.camera)
        .ok_or(FeedbackError::UnsafeCamera)?;
    let rotation = Transform::IDENTITY
        .looking_to(look.as_vec3(), up.as_vec3())
        .rotation;
    tr.translation = trans;
    tr.rotation = rotation;
    // No InputMode/CameraMode changes, no player position, network, economy,
    // save/terrain state or preview-created camera. Existing FloatingOrigin
    // and FlyCamera drive the local view after leaving the menu normally.
    Ok(())
}

/// Explicit OS drop of one locally chosen portable report. Never searches directories,
/// never follows links, never reads a save. Only fixed named E198 TOML, bounded bytes.
#[cfg(windows)]
pub(crate) fn read_local_feedback(path: &std::path::Path) -> Result<FeedbackFile, FeedbackError> {
    use std::{
        fs,
        io::Read,
        os::windows::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
        path::{Component, Prefix},
    };
    let bad = FeedbackError::InvalidPayload;
    if path.file_name().and_then(|x| x.to_str()) != Some(FILE_NAME)
        || !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
    {
        return Err(bad);
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetFinalPathNameByHandleW(
            h: *mut std::ffi::c_void,
            name: *mut u16,
            size: u32,
            flags: u32,
        ) -> u32;
    }
    let root: Vec<u16> = path
        .ancestors()
        .last()
        .ok_or(bad)?
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3) {
        return Err(bad);
    }
    for p in path.ancestors() {
        let m = fs::symlink_metadata(p).map_err(|_| bad)?;
        if m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 {
            return Err(bad);
        }
    }
    let m = fs::symlink_metadata(path).map_err(|_| bad)?;
    if !m.is_file() || m.len() == 0 || m.len() > MAX_PAYLOAD_BYTES as u64 {
        return Err(bad);
    }
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(0x00200000)
        .open(path)
        .map_err(|_| bad)?; // OPEN_REPARSE_POINT
    let m = f.metadata().map_err(|_| bad)?;
    if !m.is_file()
        || m.file_attributes() & 0x400 != 0
        || m.len() == 0
        || m.len() > MAX_PAYLOAD_BYTES as u64
    {
        return Err(bad);
    }
    // Reject a race in a parent component by checking the opened object's actual
    // normalized DOS path before reading any payload bytes.
    let mut name = vec![0u16; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(f.as_raw_handle(), name.as_mut_ptr(), name.len() as u32, 0)
    } as usize;
    if n == 0 || n >= name.len() {
        return Err(bad);
    }
    let actual = String::from_utf16(&name[..n]).map_err(|_| bad)?;
    let expected = path.to_str().ok_or(bad)?.replace('/', "\\");
    if !actual
        .strip_prefix(r"\\?\")
        .is_some_and(|s| s.eq_ignore_ascii_case(&expected))
    {
        return Err(bad);
    }
    let mut bytes = Vec::new();
    f.take(MAX_PAYLOAD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad)?;
    FeedbackFile::decode(&bytes)
}
#[cfg(not(windows))]
pub(crate) fn read_local_feedback(_: &std::path::Path) -> Result<FeedbackFile, FeedbackError> {
    Err(FeedbackError::InvalidPayload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::Balancing,
        game::home_base::HomeBase,
        planet::volume_round::VolumeRound,
        studio::report::{BuildId, NumericMetrics, ReportSession, Scene, ViewClass, ViewStamp},
        test_world::fixture::Fixture,
    };
    fn real_profile() -> (Balancing, WorldProfile) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        (values, profile)
    }
    fn real_world() -> (World, Entity, DVec3, DVec3, f64) {
        let (values, profile) = real_profile();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let radial = grid.center(HexId(30));
        let outer = round.outer_radius(&grid, radial).unwrap();
        let eye = radial * (outer + 18.);
        let look = (-radial * 0.6 + radial.any_orthonormal_vector() * 0.8).normalize();
        let origin = WorldOrigin(eye - DVec3::new(10., 20., 30.));
        let transform = Transform::from_translation((eye - origin.0).as_vec3())
            .looking_to(look.as_vec3(), radial.as_vec3());
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(round);
        let mut world = World::new();
        world.insert_resource(ice);
        world.insert_resource(grid);
        world.insert_resource(origin);
        world.insert_resource(State::new(GameState::Playing));
        world.insert_resource(SnapshotEpoch(13));
        world.insert_resource(Role::Solo);
        world.insert_resource(NetStatus::Offline);
        world.insert_resource(CameraMode::Fly);
        world.insert_resource(InputMode::Menu);
        let camera = world
            .spawn((MainCamera, transform, GlobalTransform::from(transform)))
            .id();
        (world, camera, eye, look, outer)
    }
    fn ready_report() -> ReportSession {
        let mut s = ReportSession::new(
            BuildId::new("0.1.0", &"a".repeat(40)).unwrap(),
            Scene::OpenIce,
            NumericMetrics::default(),
        );
        s.set_view(ViewStamp {
            epoch: 1,
            class: ViewClass::CertifiedIsolated,
        });
        assert!(s.offer_image());
        let ticket = s.consent_image().unwrap();
        assert!(s.accept_image(ticket));
        s
    }
    #[test]
    fn e198_real_seeded_grid_camera_location_roundtrip_and_profile_warning() {
        let (mut world, _, eye, look, _) = real_world();
        let snapshot = LocationSnapshot::from_world(&mut world).unwrap();
        assert_eq!(snapshot.location().seed(), WorldSeed(42));
        assert!(snapshot.still_current(&mut world));
        assert!(snapshot.location().eye().distance(eye) < 1e-8);
        assert!(snapshot.location().direction().distance(look) < 1e-6);
        let mut draft = FeedbackDraft::default();
        assert!(draft.prepare(None).unwrap().is_none());
        draft.set_category(Some(Category::Visual));
        draft.set_text("Edge flickers near the ridge.").unwrap();
        draft.set_location(Some(snapshot.clone()));
        let plan = draft.prepare(None).unwrap().unwrap();
        let decoded = FeedbackFile::decode(plan.bytes()).unwrap();
        assert_eq!(decoded, *plan.file());
        assert_eq!(decoded.location(), Some(snapshot.location()));
        let grid = world.resource::<PlanetGrid>();
        let profile = &world.resource::<IceWorld>().volume().unwrap().profile;
        let mut wrong = profile.clone();
        wrong.seed = WorldSeed(43);
        assert_eq!(
            decoded.location().unwrap().validate_for(&wrong, grid),
            Err(FeedbackError::WrongSeed)
        );
        let mut wrong = profile.clone();
        wrong.gasfeld_chance_pro_hex = (wrong.gasfeld_chance_pro_hex + 0.001).min(1.0);
        if wrong.gasfeld_chance_pro_hex == profile.gasfeld_chance_pro_hex {
            wrong.gasfeld_chance_pro_hex -= 0.001;
        }
        assert_eq!(
            decoded.location().unwrap().validate_for(&wrong, grid),
            Err(FeedbackError::WrongProfile)
        );
        assert!(
            decoded
                .location()
                .unwrap()
                .validate_for(profile, grid)
                .is_ok()
        );
        world.resource_mut::<SnapshotEpoch>().0 += 1;
        assert!(!snapshot.still_current(&mut world));
    }
    #[test]
    fn e198_marked_review_jump_only_camera_cancel_stale_and_wrong_world() {
        let (mut world, camera, eye, look, _) = real_world();
        let point = LocationSnapshot::from_world(&mut world).unwrap().location;
        assert_eq!(
            prepare_jump(&mut world, &point).unwrap_err(),
            FeedbackError::NotIsolatedReview
        );
        let fixture = Fixture::new(Mode::Review);
        world.insert_resource(fixture.context());
        world.insert_resource(Role::Host);
        assert_eq!(
            prepare_jump(&mut world, &point).unwrap_err(),
            FeedbackError::NotOfflineSolo
        );
        world.insert_resource(Role::Solo);
        world.insert_resource(CameraMode::Walk);
        assert_eq!(
            prepare_jump(&mut world, &point).unwrap_err(),
            FeedbackError::NotReviewFlyMenu
        );
        world.insert_resource(CameraMode::Fly);
        let preview = prepare_jump(&mut world, &point).unwrap();
        assert!(!preview.lifted_for_current_ice());
        let before = *world.get::<Transform>(camera).unwrap();
        assert_eq!(
            confirm_jump(&mut world, preview, false),
            Err(FeedbackError::Cancelled)
        );
        assert_eq!(*world.get::<Transform>(camera).unwrap(), before);
        let preview = prepare_jump(&mut world, &point).unwrap();
        world.resource_mut::<SnapshotEpoch>().0 += 1;
        assert_eq!(
            confirm_jump(&mut world, preview, true),
            Err(FeedbackError::StaleJump)
        );
        assert_eq!(*world.get::<Transform>(camera).unwrap(), before);
        let preview = prepare_jump(&mut world, &point).unwrap();
        let before_volume = world.resource::<IceWorld>().volume().unwrap();
        let (tick, removed) = (before_volume.simulation_tick, before_volume.removed_m3());
        world.get_mut::<Transform>(camera).unwrap().translation = Vec3::new(30., 40., 55.);
        let new_origin = WorldOrigin(eye - DVec3::new(88., 25., 16.));
        world.insert_resource(new_origin);
        confirm_jump(&mut world, preview, true).unwrap();
        let t = world.get::<Transform>(camera).unwrap();
        assert!(new_origin.absolute(t.translation).distance(eye) < 1e-5);
        assert!(t.forward().as_dvec3().distance(look) < 1e-6);
        let after = world.resource::<IceWorld>().volume().unwrap();
        assert_eq!((after.simulation_tick, after.removed_m3()), (tick, removed));
        assert_eq!(*world.resource::<InputMode>(), InputMode::Menu);
        assert_eq!(*world.resource::<CameraMode>(), CameraMode::Fly);
    }
    #[test]
    fn e198_matching_fresh_copy_reports_lift_before_confirmation() {
        let (mut world, _, eye, look, outer) = real_world();
        let point = {
            let grid = world.resource::<PlanetGrid>();
            let profile = &world.resource::<IceWorld>().volume().unwrap().profile;
            FeedbackLocation::create(profile, grid, eye.normalize() * (outer - 0.1), look).unwrap()
        };
        let fixture = Fixture::new(Mode::Review);
        world.insert_resource(fixture.context());
        let preview = prepare_jump(&mut world, &point).unwrap();
        assert!(preview.lifted_for_current_ice());
        assert!((preview.destination_eye().length() - outer - REVIEW_CLEARANCE_M).abs() < 1e-6);
        assert_eq!(
            confirm_jump(&mut world, preview, false),
            Err(FeedbackError::Cancelled)
        );
    }
    #[test]
    fn e198_privacy_bounded_fields_and_no_implicit_attachment() {
        let mut d = FeedbackDraft::default();
        assert!(d.prepare(None).unwrap().is_none());
        let text = "Fahrzeug clippt am Rand.\nQ7M4Z8J2\n127.0.0.1:7777\nSteam ID: 1234567890\nC:\\Users\\Private\\slot.eis\nfoo@example.invalid";
        d.set_text(text).unwrap();
        let safe = d.text().unwrap();
        assert!(safe.text().contains("Fahrzeug clippt"));
        assert_eq!(safe.redacted_count(), 5);
        let plan = d.prepare(None).unwrap().unwrap();
        let file = FeedbackFile::decode(plan.bytes()).unwrap();
        assert_eq!(file.free_text(), Some(safe.text()));
        let encoded = std::str::from_utf8(plan.bytes()).unwrap();
        for v in [
            "Q7M4Z8J2",
            "127.0.0.1",
            "Private",
            "example.invalid",
            "1234567890",
        ] {
            assert!(!encoded.contains(v));
        }
        assert!(
            file.location().is_none() && file.annotation().is_none() && file.category().is_none()
        );
        let mut bytes = [23u8; 12];
        let previous = bytes;
        assert!(!plan.paint_approved_rgb8(None, 2, 2, &mut bytes).unwrap());
        assert_eq!(bytes, previous);
        assert_eq!(
            d.set_text(&"x".repeat(MAX_TEXT_INPUT_BYTES + 1)),
            Err(FeedbackError::TextTooLarge)
        );
        assert!(FeedbackFile::decode(&vec![0; MAX_PAYLOAD_BYTES + 1]).is_err());
        assert!(FeedbackFile::decode(b"schema=1\ncategory='other'\ninvite='Q7M4Z8J2'").is_err());
        assert!(FeedbackFile::decode(b"schema=1\nfree_text='127.0.0.1:7777'").is_err());
        assert!(FeedbackFile::decode(b"schema=2\ncategory='other'").is_err());
        d.clear();
        assert!(d.prepare(None).unwrap().is_none());
    }
    #[test]
    fn e198_annotation_requires_current_separate_capture_and_preserves_original_image() {
        let mut d = FeedbackDraft::default();
        d.set_category(Some(Category::Visual));
        let rect = AnnotationRect::new(2500, 2500, 7500, 7500).unwrap();
        assert_eq!(
            d.set_annotation(None, Some(rect)),
            Err(FeedbackError::ImageNotApproved)
        );
        let mut report = ready_report();
        let t = report.ready_ticket();
        d.set_annotation(t, Some(rect)).unwrap();
        let plan = d.prepare(t).unwrap().unwrap();
        let original = vec![80u8; 64 * 64 * 3];
        let mut pixels = original.clone();
        assert_eq!(
            plan.paint_approved_rgb8(None, 64, 64, &mut pixels),
            Err(FeedbackError::ImageNotApproved)
        );
        assert_eq!(pixels, original);
        assert_eq!(
            plan.paint_approved_rgb8(t, 5000, 64, &mut pixels),
            Err(FeedbackError::InvalidAnnotation)
        );
        assert_eq!(pixels, original);
        assert!(plan.paint_approved_rgb8(t, 64, 64, &mut pixels).unwrap());
        assert_ne!(pixels, original);
        assert_eq!(&pixels[..3], &original[..3]);
        assert_eq!(
            &pixels[(32 * 64 + 32) * 3..(32 * 64 + 32) * 3 + 3],
            &original[(32 * 64 + 32) * 3..(32 * 64 + 32) * 3 + 3]
        );
        let encoded = FeedbackFile::decode(plan.bytes()).unwrap();
        assert_eq!(encoded.annotation(), Some(rect));
        report.set_view(ViewStamp {
            epoch: 2,
            class: ViewClass::Sensitive,
        });
        assert_eq!(
            d.prepare(report.ready_ticket()).unwrap_err(),
            FeedbackError::ImageNotApproved
        );
        d.clear_annotation();
        assert!(
            d.prepare(None)
                .unwrap()
                .unwrap()
                .file()
                .annotation()
                .is_none()
        );
        assert!(AnnotationRect::new(2000, 2000, 2010, 2010).is_err());
        assert!(AnnotationRect::new(0, 0, 10001, 10000).is_err());
    }
}

#[cfg(all(test, windows))]
#[test]
fn e198_explicit_local_drop_reads_only_fixed_bounded_file() {
    let root = std::env::temp_dir().join(format!("e198-drop-fixture-{}", std::process::id()));
    assert!(!root.exists());
    std::fs::create_dir(&root).unwrap();
    let path = root.join(FILE_NAME);
    let mut draft = FeedbackDraft::default();
    draft.set_category(Some(Category::Audio));
    let plan = draft.prepare(None).unwrap().unwrap();
    std::fs::write(&path, plan.bytes()).unwrap();
    assert_eq!(
        read_local_feedback(&path).unwrap().category(),
        Some(Category::Audio)
    );
    let wrong = root.join("not-a-fundort.toml");
    std::fs::write(&wrong, plan.bytes()).unwrap();
    assert!(read_local_feedback(&wrong).is_err());
    std::fs::write(&path, vec![b'x'; MAX_PAYLOAD_BYTES + 1]).unwrap();
    assert!(read_local_feedback(&path).is_err());
    std::fs::remove_file(&wrong).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(root).unwrap();
}
