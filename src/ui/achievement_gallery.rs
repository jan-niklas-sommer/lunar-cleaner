//! E164 native Cozy fieldbook gallery. E163 alone owns achievement IDs,
//! criteria, progress, eligibility, persistence and unlock receipts. This
//! module only displays actual externally supplied data and local focus.
//! No awards calculated from game stats, no fake unlock on save/rejoin.
use crate::{
    menu::{
        theme::{self, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    preferences::{LocalLanguage, Preferences},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{FocusCause, InputFocus, tab_navigation::TabIndex},
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use std::collections::{BTreeMap, BTreeSet};

const PAPER: Color = Color::srgb_u8(255, 241, 207);
const CARD: Color = Color::srgb_u8(249, 231, 184);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const DIM: Color = Color::srgb_u8(105, 123, 111);
const RUST: Color = Color::srgb_u8(141, 74, 45);
const USE_ART: &str = "ui/svg/badges";
pub const BADGE_SIZES: [u32; 4] = [24, 48, 96, 192];
const TOAST_SECONDS: f32 = 2.8;

/// Visual keys only, never synonymous with an externally persisted award ID.
/// Multiple confirmed achievements may share a motif. Two explicitly named
/// awards have distinct drawings rather than reusing a generic status icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BadgeArt {
    Breath,
    FirstVein,
    Coop,
    Fleet,
    Research,
    Orbit,
    Prestige,
    Mundgeruch,
    LeichtUebertrieben,
}
impl BadgeArt {
    pub const ALL: [Self; 9] = [
        Self::Breath,
        Self::FirstVein,
        Self::Coop,
        Self::Fleet,
        Self::Research,
        Self::Orbit,
        Self::Prestige,
        Self::Mundgeruch,
        Self::LeichtUebertrieben,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Breath => "breath",
            Self::FirstVein => "first_vein",
            Self::Coop => "coop",
            Self::Fleet => "fleet",
            Self::Research => "research",
            Self::Orbit => "orbit",
            Self::Prestige => "prestige",
            Self::Mundgeruch => "mundgeruch",
            Self::LeichtUebertrieben => "leicht_uebertrieben",
        }
    }
    pub fn png(self, state: BadgeVisual, size: u32) -> Option<String> {
        BADGE_SIZES
            .contains(&size)
            .then(|| format!("{USE_ART}/raster/{}-{}-{size}.png", self.key(), state.key()))
    }
    pub fn svg(self, state: BadgeVisual) -> String {
        format!("{USE_ART}/{}-{}.svg", self.key(), state.key())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BadgeVisual {
    Locked,
    InProgress,
    Earned,
}
impl BadgeVisual {
    pub const ALL: [Self; 3] = [Self::Locked, Self::InProgress, Self::Earned];
    pub fn key(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::InProgress => "started",
            Self::Earned => "earned",
        }
    }
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::Locked => l.text("Gesperrt", "Locked"),
            Self::InProgress => l.text("In Arbeit", "In progress"),
            Self::Earned => l.text("Freigeschaltet", "Unlocked"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadgeText {
    pub de: String,
    pub en: String,
}
impl BadgeText {
    pub fn new(de: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            de: de.into(),
            en: en.into(),
        }
    }
    pub fn get(&self, lang: LocalLanguage) -> &str {
        lang.text(&self.de, &self.en)
    }
    fn valid(&self, max: usize) -> bool {
        [&self.de, &self.en].into_iter().all(|s| {
            !s.trim().is_empty()
                && s.chars().count() <= max
                && !s.chars().any(|c| c.is_control() && c != '\n')
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GalleryEligibility {
    Eligible,
    Freeplay,
    Sandbox,
    Developer,
    Disabled(BadgeText),
}
impl GalleryEligibility {
    pub fn eligible(&self) -> bool {
        matches!(self, Self::Eligible)
    }
    pub fn reason(&self, l: LocalLanguage) -> Option<&str> {
        match self{Self::Eligible=>None,Self::Freeplay=>Some(l.text("Freeplay vergibt keine Kampagnenerfolge. Früher verdiente Abzeichen bleiben erhalten.","Freeplay does not award campaign achievements. Previously earned badges remain visible.")),Self::Sandbox=>Some(l.text("Die Sandbox ist zum Experimentieren da. Hier zählt kein neuer Erfolgsfortschritt.","Sandbox is for experimenting. New achievement progress is disabled here.")),Self::Developer=>Some(l.text("Entwicklermodus: keine Fortschritte oder Freischaltungen.","Developer mode: progress and unlocks are disabled.")),Self::Disabled(t)=>Some(t.get(l))}
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct BadgeProgress {
    pub current: f64,
    pub target: f64,
    pub exact_caption: BadgeText,
}
impl BadgeProgress {
    fn valid(&self) -> bool {
        self.current.is_finite()
            && self.target.is_finite()
            && self.current >= 0.
            && self.target > 0.
            && self.exact_caption.valid(160)
    }
    pub fn fill(&self) -> f32 {
        (self.current / self.target).clamp(0., 1.) as f32
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct AchievementEntry {
    /// Real stable E163 ID, e.g. its future typed key converted at boundary.
    /// Not parsed back into a game command; only identifies selection/receipt.
    pub id: String,
    pub artwork: BadgeArt,
    pub title: BadgeText,
    pub criterion: BadgeText,
    pub state: BadgeVisual,
    pub progress: Option<BadgeProgress>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GallerySnapshot {
    pub epoch: u64,
    pub revision: u64,
    /// Confirmed host receipt high-water at this snapshot; never a local count.
    pub unlock_floor: u64,
    pub eligibility: GalleryEligibility,
    pub entries: Vec<AchievementEntry>,
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'.' | b'-')
        })
}
impl GallerySnapshot {
    pub fn validate(&self) -> Result<(), String> {
        if self.entries.len() > 128 {
            return Err("E164 gallery exceeds confirmed catalog bound".into());
        }
        if matches!(&self.eligibility,GalleryEligibility::Disabled(t) if !t.valid(512)) {
            return Err("E164 missing localized eligibility reason".into());
        }
        let mut ids = BTreeSet::new();
        for entry in &self.entries {
            if !valid_id(&entry.id)
                || !ids.insert(&entry.id)
                || !entry.title.valid(100)
                || !entry.criterion.valid(600)
                || entry.progress.as_ref().is_some_and(|p| !p.valid())
            {
                return Err(format!(
                    "E164 invalid or duplicate source entry {}",
                    entry.id
                ));
            }
        }
        Ok(())
    }
}
/// A live, explicitly confirmed E163 award receipt. Not derived from a
/// changing progress bar or arrival of a snapshot. Rejoin floor consumes all
/// earlier receipts without presentation; no award state written here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlockNotice {
    pub epoch: u64,
    pub serial: u64,
    pub id: String,
}
#[derive(Clone, Debug, PartialEq)]
struct LocalToast {
    id: String,
    elapsed: f32,
}
#[derive(Resource, Default, Clone, Debug)]
pub struct AchievementGallery {
    snapshot: Option<GallerySnapshot>,
    selected: Option<String>,
    local_revision: u64,
    seen_serial: u64,
    toast: Option<LocalToast>,
}
impl AchievementGallery {
    pub fn snapshot(&self) -> Option<&GallerySnapshot> {
        self.snapshot.as_ref()
    }
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }
    pub fn revision(&self) -> u64 {
        self.local_revision
    }
    pub fn clear(&mut self) {
        *self = Self {
            local_revision: self.local_revision.wrapping_add(1),
            ..Default::default()
        };
    }
    fn update_selection(&mut self) {
        if self.selected.as_ref().is_none_or(|id| {
            self.snapshot
                .as_ref()
                .is_none_or(|s| !s.entries.iter().any(|e| e.id == *id))
        }) {
            self.selected = self
                .snapshot
                .as_ref()
                .and_then(|s| s.entries.first())
                .map(|e| e.id.clone());
        }
    }
    /// Explicit install on join/load/actual authority epoch switch. Even a
    /// legitimately earned row in this data does not trigger a toast.
    pub fn install_snapshot(&mut self, next: GallerySnapshot) -> Result<(), String> {
        next.validate()?;
        if self.snapshot.as_ref().is_some_and(|old| {
            old.epoch == next.epoch
                && (next.revision < old.revision
                    || next.unlock_floor < old.unlock_floor
                    || next.revision == old.revision && &next != old)
        }) {
            return Err("E164 older snapshot in same epoch".into());
        }
        self.seen_serial = if self
            .snapshot
            .as_ref()
            .is_some_and(|old| old.epoch == next.epoch)
        {
            self.seen_serial.max(next.unlock_floor)
        } else {
            next.unlock_floor
        };
        self.snapshot = Some(next);
        self.toast = None;
        self.update_selection();
        self.local_revision = self.local_revision.wrapping_add(1);
        Ok(())
    }
    /// Same-epoch live confirmed delivery only. Invalid update is atomic;
    /// repeated snapshots/receipts are silent. No progress-derived award.
    pub fn apply_live(
        &mut self,
        next: GallerySnapshot,
        notices: &[UnlockNotice],
    ) -> Result<(), String> {
        next.validate()?;
        let old = self
            .snapshot
            .as_ref()
            .ok_or("E164 install confirmed baseline before live updates")?;
        if next.epoch != old.epoch
            || next.revision < old.revision
            || next.unlock_floor < old.unlock_floor
            || notices.len() > 128
        {
            return Err("E164 stale or incompatible live delivery".into());
        }
        if next.revision == old.revision && &next != old {
            return Err("E164 conflicting same-revision data".into());
        }
        let mut seen = BTreeSet::new();
        let mut newest = None;
        for n in notices {
            if n.epoch != next.epoch
                || n.serial == 0
                || n.serial > next.unlock_floor
                || !valid_id(&n.id)
                || !seen.insert(n.serial)
            {
                return Err("E164 malformed unlock receipt".into());
            }
            if n.serial <= self.seen_serial {
                continue;
            }
            let row = next
                .entries
                .iter()
                .find(|e| e.id == n.id)
                .ok_or("E164 notice for unknown ID")?;
            if row.state != BadgeVisual::Earned {
                return Err("E164 notice without confirmed earned row".into());
            }
            // Explicit award delivery and genuinely not earned in previous
            // local baseline. Historical/rejoin data or duplicate later
            // receipt for an already earned ID never replays celebration.
            if next.eligibility.eligible()
                && old.eligibility.eligible()
                && old
                    .entries
                    .iter()
                    .any(|e| e.id == n.id && e.state != BadgeVisual::Earned)
                && newest.is_none_or(|p: &UnlockNotice| p.serial < n.serial)
            {
                newest = Some(n);
            }
        }
        // Missing receipt at new floor may be deliberate (rejoin/offline).
        // Never invent progress or replay an unknown unlock later.
        self.seen_serial = self.seen_serial.max(next.unlock_floor);
        let changed = &next != old;
        if changed {
            self.snapshot = Some(next);
            self.update_selection();
            self.local_revision = self.local_revision.wrapping_add(1);
        }
        if self
            .snapshot
            .as_ref()
            .is_none_or(|s| !s.eligibility.eligible())
            && self.toast.take().is_some()
        {
            self.local_revision = self.local_revision.wrapping_add(1);
        }
        if let Some(n) = newest {
            self.toast = Some(LocalToast {
                id: n.id.clone(),
                elapsed: 0.,
            });
            self.local_revision = self.local_revision.wrapping_add(1);
        }
        Ok(())
    }
    pub fn select(&mut self, id: &str) -> bool {
        if self.selected.as_deref() == Some(id)
            || self
                .snapshot
                .as_ref()
                .is_none_or(|s| !s.entries.iter().any(|e| e.id == id))
        {
            return false;
        }
        self.selected = Some(id.into());
        self.local_revision = self.local_revision.wrapping_add(1);
        true
    }
    pub fn shown_state(&self, e: &AchievementEntry) -> BadgeVisual {
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.eligibility.eligible())
            || e.state == BadgeVisual::Earned
        {
            e.state
        } else {
            BadgeVisual::Locked
        }
    }
    pub fn visible_progress<'a>(&self, e: &'a AchievementEntry) -> Option<&'a BadgeProgress> {
        self.snapshot
            .as_ref()
            .filter(|s| s.eligibility.eligible())
            .and(e.progress.as_ref())
    }
    pub fn unavailable(&self, e: &AchievementEntry) -> bool {
        self.snapshot
            .as_ref()
            .is_none_or(|s| !s.eligibility.eligible())
            && e.state != BadgeVisual::Earned
    }
    pub fn toast_id(&self) -> Option<&str> {
        self.toast.as_ref().map(|t| t.id.as_str())
    }
    pub fn advance_visual(&mut self, dt: f32) {
        if let Some(t) = &mut self.toast {
            if dt.is_finite() && dt >= 0. {
                t.elapsed += dt.min(0.25);
            }
            if t.elapsed >= TOAST_SECONDS {
                self.toast = None;
                self.local_revision = self.local_revision.wrapping_add(1);
            }
        }
    }
    pub fn badge_scale(&self, id: &str, reduced_motion: bool) -> f32 {
        if reduced_motion {
            return 1.;
        }
        self.toast.as_ref().filter(|t| t.id == id).map_or(1., |t| {
            let a = (t.elapsed / 0.85).clamp(0., 1.);
            1. + 0.065 * (std::f32::consts::PI * a).sin().max(0.)
        })
    }
}

/// Art paths refer to the new, original E164 production SVG sources and
/// exact raster exports, not duplicated E185 Studio art and not stored awards.
#[derive(Resource, Default)]
pub struct GalleryArtAssets {
    images: BTreeMap<(BadgeArt, BadgeVisual, u32), Handle<Image>>,
    loaded: bool,
}
impl GalleryArtAssets {
    pub fn image(&self, art: BadgeArt, state: BadgeVisual, size: u32) -> Option<Handle<Image>> {
        self.images.get(&(art, state, size)).cloned()
    }
}
fn load_art(server: Option<Res<AssetServer>>, mut a: ResMut<GalleryArtAssets>) {
    let Some(server) = server else { return };
    for id in BadgeArt::ALL {
        for state in BadgeVisual::ALL {
            for size in [48, 96, 192] {
                a.images
                    .insert((id, state, size), server.load(id.png(state, size).unwrap()));
            }
        }
    }
    a.loaded = true;
}

/// Mount *inside the existing shared Lunex ShellPanel* owned by the active
/// menu route. No additional application-wide camera, root or input mapping.
/// Native flex descendants respect Lunex's current responsive width.
#[derive(Component, Default)]
pub struct AchievementGalleryPanel {
    rendered: Option<(u64, LocalLanguage, bool)>,
}
pub fn mount(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        AchievementGalleryPanel::default(),
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(10.),
            ..default()
        },
    ));
}
#[derive(Component, Clone, Debug)]
pub struct AchievementCard {
    pub id: String,
}
#[derive(Component, Clone, Debug)]
struct AnimatedBadge(String);
#[derive(Resource, Default)]
struct PendingGalleryFocus(Option<String>);
fn activate(
    event: On<Activate>,
    cards: Query<&AchievementCard>,
    mut g: ResMut<AchievementGallery>,
    mut signals: Option<ResMut<UiSignals>>,
    mut restore: ResMut<PendingGalleryFocus>,
) {
    let Ok(card) = cards.get(event.entity) else {
        return;
    };
    if g.select(&card.id) {
        restore.0 = Some(card.id.clone());
        if let Some(s) = signals.as_deref_mut() {
            s.emit(UiSignal::Activate);
        }
    }
}
fn restore_focus(
    mut pending: ResMut<PendingGalleryFocus>,
    mut focus: Option<ResMut<InputFocus>>,
    cards: Query<(Entity, &AchievementCard)>,
) {
    let Some(id) = pending.0.take() else { return };
    let Some(focus) = focus.as_deref_mut() else {
        return;
    };
    if let Some((entity, _)) = cards.iter().find(|(_, c)| c.id == id) {
        focus.set(entity, FocusCause::Navigated);
    }
}

fn paint(
    g: Res<AchievementGallery>,
    focus: Option<Res<InputFocus>>,
    mut cards: Query<(
        Entity,
        &AchievementCard,
        &Hovered,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    let selected = g.selected();
    for (id, card, hovered, mut fill, mut edge) in &mut cards {
        let focused = focus.as_deref().is_some_and(|f| f.get() == Some(id));
        let active = selected == Some(card.id.as_str());
        fill.0 = if active {
            MINT
        } else if hovered.get() {
            PAPER
        } else {
            CARD
        };
        *edge = BorderColor::all(if focused {
            RUST
        } else if active {
            INK
        } else {
            DIM
        });
    }
}
fn visual_time(
    time: Option<Res<Time<Real>>>,
    prefs: Option<Res<Preferences>>,
    mut g: ResMut<AchievementGallery>,
    mut images: Query<(&AnimatedBadge, &mut UiTransform)>,
) {
    g.advance_visual(time.as_deref().map_or(0., Time::delta_secs));
    let reduce = prefs.as_deref().is_some_and(|p| p.reduced_motion);
    for (id, mut t) in &mut images {
        t.scale = Vec2::splat(g.badge_scale(&id.0, reduce));
    }
}
fn label(parent: &mut ChildSpawnerCommands, text: impl Into<String>, role: TypeRole, color: Color) {
    theme::label_color(parent, text, role, color);
}
fn badge(
    parent: &mut ChildSpawnerCommands,
    a: &GalleryArtAssets,
    e: &AchievementEntry,
    g: &AchievementGallery,
    size: u32,
) {
    let state = g.shown_state(e);
    if let Some(img) = a.image(e.artwork, state, size) {
        parent.spawn((
            ImageNode::new(img),
            AnimatedBadge(e.id.clone()),
            UiTransform::default(),
            Pickable::IGNORE,
            Node {
                width: px(size as f32),
                height: px(size as f32),
                flex_shrink: 0.,
                ..default()
            },
        ));
    } else {
        label(parent, "…", TypeRole::Caption, DIM);
    }
}
fn state_label(g: &AchievementGallery, e: &AchievementEntry, l: LocalLanguage) -> &'static str {
    if g.unavailable(e) {
        l.text("Nicht verfügbar", "Unavailable")
    } else {
        g.shown_state(e).label(l)
    }
}
fn box_node(background: Color) -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: percent(100.),
            min_width: px(0.),
            padding: UiRect::all(px(14.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(10.)),
            row_gap: px(8.),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(background),
        BorderColor::all(INK),
    )
}
fn card(
    parent: &mut ChildSpawnerCommands,
    g: &AchievementGallery,
    a: &GalleryArtAssets,
    e: &AchievementEntry,
    i: usize,
    l: LocalLanguage,
) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            TabIndex(i as i32),
            WidgetKey(format!("achievement:{}", e.id)),
            AchievementCard { id: e.id.clone() },
            Node {
                width: px(154.),
                min_width: px(144.),
                max_width: percent(100.),
                min_height: px(144.),
                flex_grow: 1.,
                flex_shrink: 0.,
                padding: UiRect::all(px(8.)),
                border: UiRect::all(px(2.)),
                border_radius: BorderRadius::all(px(9.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(CARD),
            BorderColor::all(DIM),
        ))
        .with_children(|c| {
            badge(c, a, e, g, 96);
            label(c, e.title.get(l), TypeRole::Body, INK);
            label(
                c,
                state_label(g, e, l),
                TypeRole::Caption,
                if g.unavailable(e) { DIM } else { INK },
            );
        });
}
pub fn build_gallery(
    parent: &mut ChildSpawnerCommands,
    g: &AchievementGallery,
    a: &GalleryArtAssets,
    l: LocalLanguage,
) {
    parent.spawn(box_node(PAPER)).with_children(|c| {
        label(
            c,
            l.text(
                "EXPEDITIONSFELDBUCH / ABZEICHEN",
                "EXPEDITION FIELD BOOK / BADGES",
            ),
            TypeRole::Overline,
            DIM,
        );
        label(
            c,
            l.text("Deine Entdeckungen", "Your discoveries"),
            TypeRole::Heading,
            INK,
        );
        let Some(s) = g.snapshot() else {
            label(
                c,
                l.text(
                    "Noch keine bestätigten Kampagnendaten.",
                    "No confirmed campaign data yet.",
                ),
                TypeRole::Body,
                DIM,
            );
            return;
        };
        if let Some(reason) = s.eligibility.reason(l) {
            c.spawn(box_node(APRICOT)).with_children(|c| {
                label(
                    c,
                    l.text(
                        "Keine neuen Erfolge in diesem Modus",
                        "New achievements disabled in this mode",
                    ),
                    TypeRole::Body,
                    INK,
                );
                label(c, reason, TypeRole::Caption, INK);
            });
        } else if s.entries.is_empty() {
            label(
                c,
                l.text(
                    "Noch keine bestätigten Kriterien.",
                    "No confirmed criteria yet.",
                ),
                TypeRole::Body,
                DIM,
            );
        } else {
            label(
                c,
                format!(
                    "{} / {} {}",
                    s.entries
                        .iter()
                        .filter(|e| e.state == BadgeVisual::Earned)
                        .count(),
                    s.entries.len(),
                    l.text("bestätigte Abzeichen", "confirmed badges")
                ),
                TypeRole::Metric,
                INK,
            );
        }
        if let Some(id) = g.toast_id() {
            if let Some(e) = s.entries.iter().find(|e| e.id == id) {
                label(
                    c,
                    format!(
                        "{}  ·  {}",
                        l.text("Neu freigeschaltet", "Newly unlocked"),
                        e.title.get(l)
                    ),
                    TypeRole::Body,
                    RUST,
                );
            }
        }
        if let Some(e) = g
            .selected()
            .and_then(|id| s.entries.iter().find(|e| e.id == id))
        {
            c.spawn((
                Node {
                    width: percent(100.),
                    min_width: px(0.),
                    padding: UiRect::all(px(10.)),
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(14.),
                    row_gap: px(8.),
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(10.)),
                    ..default()
                },
                BackgroundColor(MINT),
                BorderColor::all(DIM),
            ))
            .with_children(|d| {
                badge(d, a, e, g, 192);
                d.spawn(Node {
                    min_width: px(200.),
                    flex_basis: px(220.),
                    flex_grow: 1.,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.),
                    ..default()
                })
                .with_children(|copy| {
                    label(copy, e.title.get(l), TypeRole::Heading, INK);
                    label(copy, state_label(g, e, l), TypeRole::Caption, DIM);
                    label(copy, e.criterion.get(l), TypeRole::Body, INK);
                    if let Some(p) = g.visible_progress(e) {
                        copy.spawn((
                            Node {
                                width: percent(100.),
                                height: px(15.),
                                border: UiRect::all(px(2.)),
                                border_radius: BorderRadius::all(px(7.)),
                                ..default()
                            },
                            BackgroundColor(PAPER),
                            BorderColor::all(INK),
                        ))
                        .with_children(|bar| {
                            bar.spawn((
                                Node {
                                    width: percent(p.fill() * 100.),
                                    height: percent(100.),
                                    border_radius: BorderRadius::all(px(4.)),
                                    ..default()
                                },
                                BackgroundColor(APRICOT),
                            ));
                        });
                        label(copy, p.exact_caption.get(l), TypeRole::Metric, INK);
                    }
                });
            });
        }
        c.spawn(Node {
            width: percent(100.),
            min_width: px(0.),
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(9.),
            row_gap: px(9.),
            ..default()
        })
        .with_children(|row| {
            for (i, e) in s.entries.iter().enumerate() {
                card(row, g, a, e, i, l);
            }
        });
    });
}
fn refresh(
    mut commands: Commands,
    g: Res<AchievementGallery>,
    a: Res<GalleryArtAssets>,
    prefs: Option<Res<Preferences>>,
    focus: Option<Res<InputFocus>>,
    cards: Query<&AchievementCard>,
    mut pending: ResMut<PendingGalleryFocus>,
    mut roots: Query<(Entity, &mut AchievementGalleryPanel)>,
) {
    let l = prefs.as_deref().map_or(LocalLanguage::De, |p| p.language);
    let key = (g.revision(), l, a.loaded);
    for (entity, mut root) in &mut roots {
        if root.rendered == Some(key) {
            continue;
        }
        if let Some(id) = focus
            .as_deref()
            .and_then(|f| f.get())
            .and_then(|e| cards.get(e).ok())
            .map(|c| c.id.clone())
        {
            pending.0 = g
                .snapshot()
                .and_then(|s| s.entries.iter().any(|e| e.id == id).then_some(id))
                .or_else(|| g.selected().map(str::to_owned));
        }
        root.rendered = Some(key);
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|c| build_gallery(c, &g, &a, l));
    }
}
pub struct AchievementGalleryPlugin;
impl Plugin for AchievementGalleryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AchievementGallery>()
            .init_resource::<GalleryArtAssets>()
            .init_resource::<PendingGalleryFocus>()
            .add_observer(activate)
            .add_systems(Startup, load_art)
            .add_systems(Update, (visual_time, refresh, restore_focus, paint).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        ecs::system::SystemState,
        input_focus::tab_navigation::{NavAction, TabGroup, TabNavigation},
    };
    /// A typed adapter fixture, explicitly not E163 persistence or a live
    /// award catalog. External IDs/criteria deliberately differ from art keys.
    fn snapshot() -> GallerySnapshot {
        GallerySnapshot {
            epoch: 7,
            revision: 1,
            unlock_floor: 10,
            eligibility: GalleryEligibility::Eligible,
            entries: vec![
                AchievementEntry {
                    id: "test.bad_breath".into(),
                    artwork: BadgeArt::Mundgeruch,
                    title: BadgeText::new("Mundgeruch", "Bad Breath"),
                    criterion: BadgeText::new(
                        "Vom bestätigten Katalog geliefertes Atemkriterium.",
                        "Breath criterion supplied by confirmed catalog.",
                    ),
                    state: BadgeVisual::InProgress,
                    progress: Some(BadgeProgress {
                        current: 12.25,
                        target: 25.,
                        exact_caption: BadgeText::new(
                            "12,25 / 25 m³ bestätigt",
                            "12.25 / 25 m³ confirmed",
                        ),
                    }),
                },
                AchievementEntry {
                    id: "test.orbit".into(),
                    artwork: BadgeArt::LeichtUebertrieben,
                    title: BadgeText::new("Leicht übertrieben", "Slight Overkill"),
                    criterion: BadgeText::new(
                        "Vom bestätigten Katalog geliefertes Orbitkriterium.",
                        "Orbit criterion supplied by confirmed catalog.",
                    ),
                    state: BadgeVisual::Locked,
                    progress: None,
                },
            ],
        }
    }
    #[test]
    fn e164_confirmed_live_notices_only_rejoin_stale_or_disabled_never_repeat() {
        let mut gallery = AchievementGallery::default();
        let original = snapshot();
        assert!(gallery.apply_live(original.clone(), &[]).is_err());
        gallery.install_snapshot(original.clone()).unwrap();
        assert_eq!(gallery.toast_id(), None);
        let mut earned = original.clone();
        earned.revision += 1;
        earned.unlock_floor = 11;
        earned.entries[0].state = BadgeVisual::Earned;
        earned.entries[0].progress.as_mut().unwrap().current = 25.;
        // Missing explicit live receipt means a snapshot is silent even if
        // confirmed state became earned: never infer a toast from numbers.
        let mut quiet = gallery.clone();
        quiet.apply_live(earned.clone(), &[]).unwrap();
        assert_eq!(quiet.toast_id(), None);
        let notice = UnlockNotice {
            epoch: 7,
            serial: 11,
            id: "test.bad_breath".into(),
        };
        gallery
            .apply_live(earned.clone(), &[notice.clone()])
            .unwrap();
        assert_eq!(gallery.toast_id(), Some("test.bad_breath"));
        gallery.advance_visual(0.25);
        assert!(gallery.badge_scale("test.bad_breath", false) > 1.);
        assert_eq!(gallery.badge_scale("test.bad_breath", true), 1.);
        for _ in 0..15 {
            gallery.advance_visual(0.25);
        }
        assert_eq!(gallery.toast_id(), None);
        gallery
            .apply_live(earned.clone(), &[notice.clone()])
            .unwrap();
        assert_eq!(gallery.toast_id(), None);
        let mut rejoin = earned.clone();
        rejoin.epoch = 8;
        rejoin.revision = 1;
        gallery.install_snapshot(rejoin.clone()).unwrap();
        assert_eq!(gallery.toast_id(), None);
        assert!(gallery.apply_live(rejoin.clone(), &[notice]).is_err());
        assert_eq!(gallery.snapshot(), Some(&rejoin));
        let mut disabled = rejoin.clone();
        disabled.revision += 1;
        disabled.eligibility = GalleryEligibility::Freeplay;
        gallery.apply_live(disabled.clone(), &[]).unwrap();
        assert_eq!(
            gallery.shown_state(&disabled.entries[0]),
            BadgeVisual::Earned
        );
        assert!(gallery.visible_progress(&disabled.entries[0]).is_none());
        assert!(gallery.visible_progress(&disabled.entries[1]).is_none());
        assert!(gallery.unavailable(&disabled.entries[1]));
        let mut later = disabled.clone();
        later.revision += 1;
        later.unlock_floor += 1;
        later.entries[1].state = BadgeVisual::Earned;
        gallery
            .apply_live(
                later.clone(),
                &[UnlockNotice {
                    epoch: 8,
                    serial: 12,
                    id: "test.orbit".into(),
                }],
            )
            .unwrap();
        assert_eq!(gallery.toast_id(), None);
        let mut corrupted = later.clone();
        corrupted.revision += 1;
        corrupted.entries[0].progress.as_mut().unwrap().target = f64::NAN;
        assert!(gallery.apply_live(corrupted, &[]).is_err());
        assert_eq!(gallery.snapshot(), Some(&later));
        let mut duplicate = later.clone();
        duplicate.revision += 1;
        duplicate.entries.push(duplicate.entries[0].clone());
        assert!(gallery.apply_live(duplicate, &[]).is_err());
        assert_eq!(gallery.snapshot(), Some(&later));
    }
    #[test]
    fn e164_native_tab_navigation_activate_and_language_rebuild_keep_selection() {
        let mut app = App::new();
        app.add_plugins(AchievementGalleryPlugin)
            .init_resource::<Preferences>()
            .init_resource::<InputFocus>()
            .init_resource::<UiSignals>();
        app.world_mut()
            .resource_mut::<AchievementGallery>()
            .install_snapshot(snapshot())
            .unwrap();
        // Actual native Button/TabIndex/Activate and shared menu tab group;
        // no synthetic key-to-award mapping and no rendering/GPU needed.
        let group = app
            .world_mut()
            .spawn((TabGroup::modal(), Node::default()))
            .id();
        let panel = app
            .world_mut()
            .spawn((AchievementGalleryPanel::default(), Node::default()))
            .id();
        app.world_mut().entity_mut(group).add_child(panel);
        app.update();
        let cards = |w: &mut World| {
            let mut q = w.query::<(Entity, &AchievementCard, &TabIndex, &Button)>();
            q.iter(w)
                .map(|(e, c, t, _)| (c.id.clone(), (e, t.0)))
                .collect::<BTreeMap<_, _>>()
        };
        let initial = cards(app.world_mut());
        assert_eq!(initial.len(), 2);
        let first = initial["test.bad_breath"].0;
        let second = initial["test.orbit"].0;
        // Headless fixture has no render visibility propagation. Actual
        // TabNavigation prunes the subtree at any hidden ancestor, so mark
        // the complete expected-visible gallery fixture, not just cards.
        let mut visible = app.world_mut().query_filtered::<Entity, With<InheritedVisibility>>();
        let entities: Vec<_> = visible.iter(app.world()).collect();
        for entity in entities {
            app.world_mut().entity_mut(entity).insert(InheritedVisibility::VISIBLE);
        }
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(first, FocusCause::Navigated);
        // This is the actual TabNavigation API used by gamepad.ui_next.
        let mut nav = SystemState::<TabNavigation>::new(app.world_mut());
        let next = nav
            .get(app.world())
            .expect("actual TabNavigation system parameter")
            .navigate(app.world().resource::<InputFocus>(), NavAction::Next)
            .unwrap();
        assert_eq!(next, second);
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(next, FocusCause::Navigated);
        app.world_mut().trigger(Activate { entity: next });
        app.update();
        assert_eq!(
            app.world().resource::<AchievementGallery>().selected(),
            Some("test.orbit")
        );
        let rebuilt = cards(app.world_mut());
        assert_eq!(
            app.world().resource::<InputFocus>().get(),
            Some(rebuilt["test.orbit"].0)
        );
        let texts = |w: &mut World| {
            let mut q = w.query::<&Text>();
            q.iter(w).map(|t| t.0.clone()).collect::<Vec<_>>()
        };
        assert!(
            texts(app.world_mut())
                .iter()
                .any(|t| t == "Leicht übertrieben")
        );
        app.world_mut().resource_mut::<Preferences>().language = LocalLanguage::En;
        app.update();
        let en = cards(app.world_mut());
        assert_eq!(
            app.world().resource::<InputFocus>().get(),
            Some(en["test.orbit"].0)
        );
        assert!(
            texts(app.world_mut())
                .iter()
                .any(|t| t == "Slight Overkill")
        );
        let mut disabled = snapshot();
        disabled.revision = 2;
        disabled.eligibility = GalleryEligibility::Sandbox;
        app.world_mut()
            .resource_mut::<AchievementGallery>()
            .apply_live(disabled, &[])
            .unwrap();
        app.update();
        let actual = texts(app.world_mut());
        assert!(
            actual
                .iter()
                .any(|t| t.contains("Sandbox is for experimenting"))
        );
        assert!(!actual.iter().any(|t| t.contains("m³ confirmed")));
        assert_eq!(
            app.world().resource::<AchievementGallery>().toast_id(),
            None
        );
    }
    #[test]
    fn e164_native_sources_and_all_actual_alpha_png_sizes_distinct() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut distinct = BTreeSet::new();
        for a in BadgeArt::ALL {
            for state in BadgeVisual::ALL {
                let s = std::fs::read_to_string(base.join(a.svg(state))).unwrap();
                assert!(s.contains("id=\"illustration\"") && s.contains("id=\"state_marker\""));
                for size in BADGE_SIZES {
                    let png = std::fs::read(base.join(a.png(state, size).unwrap())).unwrap();
                    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
                    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), size);
                    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), size);
                    assert_eq!(png[25], 6);
                    assert!(distinct.insert(png));
                }
            }
        }
        assert_eq!(distinct.len(), 108);
    }
}
