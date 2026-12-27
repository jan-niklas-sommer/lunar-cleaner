//! E128 native research fieldbook. Rendering, focusable controls and *typed
//! intent* only. ResearchState + Ledger own the actual quote and purchase.
//! No second wallet, local unlock, player authentication or network order.
use crate::{
    economy::{
        ledger::Ledger,
        research::{
            PurchaseStatus, QuoteStatus, ResearchNode, ResearchPurchaseIntent,
            ResearchPurchaseOutcomes, ResearchQuote, ResearchReceipt, ResearchState, ResearchTrack,
            all_nodes,
        },
    },
    input::InputMode,
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    net::sync::NetStatus,
    preferences::{LocalLanguage, Preferences},
    session::{FrozenCampaignProfile, GameState, LocalPlayer, Players, Role, SnapshotEpoch},
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::tab_navigation::TabIndex,
    prelude::*,
    ui::{InteractionDisabled, UiSystems},
    ui_widgets::{Activate, Button},
};

const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const SECONDARY: Color = Color::srgb_u8(54, 85, 81);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(131, 57, 38);
const PAPER_DIM: Color = Color::srgb_u8(238, 221, 185);
const ERROR_PAPER: Color = Color::srgb_u8(254, 226, 203);

/// Closed, already accepted original art from the Cozy kit. No new external
/// image dependency, weapon diagram, icon font or fake purchase badge.
pub const TRACK_ART: [&str; 5] = [
    "studio/cozy/icons/equipment/raster/feuerstock-48.png",
    "studio/cozy/icons/status/raster/ice-crystal-48.png",
    "studio/cozy/icons/equipment/raster/unimog-48.png",
    "studio/cozy/icons/heater/raster/erklaeren-48.png",
    "studio/cozy/icons/status/raster/resource-plasma-48.png",
];
pub const WALLET_ART: &str = "studio/cozy/icons/status/raster/resource-money-48.png";
#[derive(Resource, Default, Clone)]
pub struct ResearchArt {
    tracks: [Handle<Image>; 5],
    wallet: Handle<Image>,
    loaded: bool,
}
fn load_art(server: Option<Res<AssetServer>>, mut art: ResMut<ResearchArt>) {
    let Some(server) = server else {
        return;
    };
    for (i, key) in TRACK_ART.into_iter().enumerate() {
        art.tracks[i] = server.load(key);
    }
    art.wallet = server.load(WALLET_ART);
    art.loaded = true;
}

/// Adapter must deliberately enable actual purchases only when it can send
/// the real authenticated host Action. Without it, quotes remain readable
/// but every purchase button is inert (including direct Activate events).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResearchUiAccess {
    pub enabled: bool,
}
#[derive(Resource, Default, Debug)]
pub struct ResearchPending {
    next_token: u64,
    active: Option<ResearchPurchaseIntent>,
}
impl ResearchPending {
    pub fn waiting(&self, epoch: u64) -> Option<ResearchPurchaseIntent> {
        self.active.filter(|r| r.epoch == epoch)
    }
    /// Clear only the same actual UI token resolved by the authenticated
    /// adapter (own host receipt or actual adapter send/cancel failure).
    /// A partner receipt, stale epoch or late similar purchase cannot
    /// acknowledge the current request just because its target is identical.
    pub fn finish(&mut self, expected: ResearchPurchaseIntent) -> bool {
        if self.active == Some(expected) {
            self.active = None;
            true
        } else {
            false
        }
    }
    fn issue(&mut self, target: ResearchNode, epoch: u64) -> Option<ResearchPurchaseIntent> {
        if self.waiting(epoch).is_some() {
            return None;
        }
        self.next_token = self.next_token.checked_add(1)?;
        let r = ResearchPurchaseIntent {
            target,
            epoch,
            token: self.next_token,
        };
        self.active = Some(r);
        Some(r)
    }
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResearchBuy(pub ResearchNode);
fn activate(
    event: On<Activate>,
    buttons: Query<&ResearchBuy, Without<InteractionDisabled>>,
    access: Res<ResearchUiAccess>,
    state: Option<Res<ResearchState>>,
    ledger: Option<Res<Ledger>>,
    profile: Option<Res<FrozenCampaignProfile>>,
    outcomes: Option<Res<ResearchPurchaseOutcomes>>,
    feedback: Option<ResMut<ResearchFeedback>>,
    epoch: Option<Res<SnapshotEpoch>>,
    game: Option<Res<State<GameState>>>,
    mode: Option<Res<InputMode>>,
    session: (
        Option<Res<Role>>,
        Option<Res<NetStatus>>,
        Option<Res<Players>>,
        Option<Res<LocalPlayer>>,
    ),
    mut pending: ResMut<ResearchPending>,
    mut requests: MessageWriter<ResearchPurchaseIntent>,
    mut signals: Option<ResMut<UiSignals>>,
) {
    let Ok(button) = buttons.get(event.entity) else {
        return;
    };
    let (Some(state), Some(ledger), Some(epoch)) = (state, ledger, epoch) else {
        return;
    };
    // Menu/Shop ownership is supplied by the existing root UI. No input
    // path from play, camera, loading or another modal.
    let (role, status, players, local) = session;
    let connected = local
        .as_ref()
        .and_then(|p| players.as_ref()?.get(p.0))
        .is_some_and(|p| p.connected);
    let guest_ready =
        role.as_deref() != Some(&Role::Guest) || status.as_deref() == Some(&NetStatus::Connected);
    if !access.enabled
        || !connected
        || !guest_ready
        || role.is_none()
        || outcomes.is_none()
        || profile.as_ref().is_none_or(|p| !matches_profile(&state, p))
        || game.as_ref().is_none_or(|g| *g.get() != GameState::Playing)
        || !matches!(mode.as_deref(), Some(InputMode::Menu | InputMode::Shop))
    {
        return;
    }
    let quote = state.quote(&ledger, button.0);
    if quote.status != QuoteStatus::Ready || pending.waiting(epoch.0).is_some() {
        if let Some(signals) = signals.as_deref_mut() {
            signals.emit(UiSignal::Reject);
        }
        return;
    }
    if let Some(intent) = pending.issue(button.0, epoch.0) {
        if let Some(mut f) = feedback {
            f.last = None;
        }
        requests.write(intent);
        if let Some(signals) = signals.as_deref_mut() {
            signals.emit(UiSignal::Activate);
        }
    }
}

#[derive(Resource, Default, Debug)]
struct ResearchFeedback {
    last: Option<(u64, ResearchReceipt)>,
}
fn matches_profile(state: &ResearchState, profile: &FrozenCampaignProfile) -> bool {
    let snapshot = state.snapshot();
    let frozen = profile.settings();
    snapshot.profile_id == frozen.profil_id && snapshot.rules == frozen.forschung
}
fn invalidate_pending(epoch: Option<Res<SnapshotEpoch>>, mut pending: ResMut<ResearchPending>) {
    if pending
        .active
        .is_some_and(|p| epoch.as_ref().is_none_or(|e| e.0 != p.epoch))
    {
        pending.active = None;
    }
}
fn synchronize_access(world: &mut World) -> bool {
    if !world.contains_resource::<ResearchUiAccess>() {
        return false;
    }
    let profile = world.get_resource::<FrozenCampaignProfile>();
    let state = world.get_resource::<ResearchState>();
    let campaign = profile.is_some();
    let role = world.get_resource::<Role>().copied();
    let connected = world
        .get_resource::<LocalPlayer>()
        .and_then(|local| {
            world
                .get_resource::<Players>()
                .and_then(|ps| ps.get(local.0))
        })
        .is_some_and(|p| p.connected);
    let status = world.get_resource::<NetStatus>();
    let guest_ready = role != Some(Role::Guest) || status == Some(&NetStatus::Connected);
    let enabled = campaign
        && profile
            .zip(state)
            .is_some_and(|(p, s)| matches_profile(s, p))
        && world.contains_resource::<Ledger>()
        && world.contains_resource::<ResearchPurchaseOutcomes>()
        && world.contains_resource::<bevy::ecs::message::Messages<ResearchPurchaseIntent>>()
        && world
            .get_resource::<State<GameState>>()
            .is_some_and(|s| *s.get() == GameState::Playing)
        && connected
        && role.is_some()
        && guest_ready;
    world
        .resource_mut::<ResearchUiAccess>()
        .set_if_neq(ResearchUiAccess { enabled });
    campaign
}
/// Only actual typed receipt from the existing authority adapter can resolve
/// a pending UI token. Never fabricate code based on local funds or rank.
fn resolve_outcome(world: &mut World) {
    let epoch = world.get_resource::<SnapshotEpoch>().map(|e| e.0);
    let active = world.resource::<ResearchPending>().active;
    let has_owner = world.contains_resource::<FrozenCampaignProfile>()
        && world.contains_resource::<ResearchPurchaseOutcomes>();
    if let Some(intent) = active {
        if epoch != Some(intent.epoch) || !has_owner {
            world.resource_mut::<ResearchPending>().finish(intent);
        } else if let Some(receipt) = world
            .get_resource_mut::<ResearchPurchaseOutcomes>()
            .and_then(|mut outcomes| outcomes.take(intent.token, intent.epoch))
        {
            if receipt.request.target == intent.target
                && world.resource_mut::<ResearchPending>().finish(intent)
            {
                world.resource_mut::<ResearchFeedback>().last = Some((intent.epoch, receipt));
            }
        }
    }
    let outdated = world
        .resource::<ResearchFeedback>()
        .last
        .as_ref()
        .is_some_and(|(e, _)| epoch != Some(*e) || !has_owner);
    if outdated {
        world.resource_mut::<ResearchFeedback>().last = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Owned,
    PreviousRank,
    MissingPrerequisite,
    Funds,
    Invalid,
    PendingThis,
    PendingOther,
    ServiceUnavailable,
}
fn availability(
    quote: &ResearchQuote,
    enabled: bool,
    pending: Option<ResearchNode>,
) -> Availability {
    match quote.status {
        QuoteStatus::InvalidTarget => Availability::Invalid,
        QuoteStatus::AlreadyOwned => Availability::Owned,
        QuoteStatus::OutOfSequence => Availability::PreviousRank,
        QuoteStatus::MissingPrerequisite => Availability::MissingPrerequisite,
        QuoteStatus::InsufficientFunds => Availability::Funds,
        QuoteStatus::Ready if pending == Some(quote.node) => Availability::PendingThis,
        QuoteStatus::Ready if pending.is_some() => Availability::PendingOther,
        QuoteStatus::Ready if !enabled => Availability::ServiceUnavailable,
        QuoteStatus::Ready => Availability::Ready,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct RankView {
    pub quote: ResearchQuote,
    pub status: Availability,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ResearchPathView {
    pub track: ResearchTrack,
    pub rank: u8,
    pub factor: f64,
    pub ranks: Vec<RankView>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ResearchPage {
    /// None means no matching actual campaign resources, NOT zero balance or
    /// a store of donated demo unlocks.
    pub balance: Option<f64>,
    pub purchasing_enabled: bool,
    pub profile_id: Option<String>,
    pub owned: u8,
    pub pending: Option<ResearchNode>,
    pub feedback: Option<ResearchReceipt>,
    pub paths: Vec<ResearchPathView>,
}
impl ResearchPage {
    pub fn capture(
        state: Option<&ResearchState>,
        ledger: Option<&Ledger>,
        access: ResearchUiAccess,
        pending: Option<ResearchPurchaseIntent>,
    ) -> Self {
        let (Some(state), Some(ledger)) = (state, ledger) else {
            return Self {
                balance: None,
                purchasing_enabled: false,
                profile_id: None,
                owned: 0,
                pending: None,
                feedback: None,
                paths: Vec::new(),
            };
        };
        let pending = pending.map(|x| x.target);
        let paths = ResearchTrack::ALL
            .into_iter()
            .map(|track| {
                let ranks = all_nodes()
                    .filter(|n| n.track == track)
                    .map(|target| {
                        let quote = state.quote(ledger, target);
                        let status = availability(&quote, access.enabled, pending);
                        RankView { quote, status }
                    })
                    .collect();
                ResearchPathView {
                    track,
                    rank: state.rank(track),
                    factor: state.factor(track),
                    ranks,
                }
            })
            .collect::<Vec<_>>();
        let rank_sum = paths.iter().map(|p| p.rank).sum();
        Self {
            balance: ledger.money.is_finite().then_some(ledger.money),
            purchasing_enabled: access.enabled,
            profile_id: Some(state.snapshot().profile_id),
            owned: rank_sum,
            pending,
            feedback: None,
            paths,
        }
    }
}
/// Small immutable view model for the root's existing rebuild mechanism.

pub fn capture_world(world: &World) -> ResearchPage {
    let gate = world
        .get_resource::<ResearchUiAccess>()
        .copied()
        .unwrap_or_default();
    let epoch = world.get_resource::<SnapshotEpoch>().map(|e| e.0);
    let pending = epoch.and_then(|e| {
        world
            .get_resource::<ResearchPending>()
            .and_then(|p| p.waiting(e))
    });
    let state = world.get_resource::<ResearchState>().filter(|state| {
        world
            .get_resource::<FrozenCampaignProfile>()
            .is_some_and(|p| matches_profile(state, p))
    });
    let mut page = ResearchPage::capture(state, world.get_resource::<Ledger>(), gate, pending);
    page.feedback = world
        .get_resource::<ResearchFeedback>()
        .and_then(|r| r.last)
        .filter(|(e, _)| Some(*e) == epoch)
        .map(|(_, r)| r);
    page
}
/// Outer menu observes only structural quote/receipt changes. Wallet text is
/// updated in place; a fast income tick never rebuilds focus or scroll.
impl ResearchPage {
    pub fn shape_key(&self) -> Self {
        let mut key = self.clone();
        key.balance = None;
        key
    }
}
#[derive(Resource, Default)]
pub struct ResearchDisplay {
    pub explicit_campaign: bool,
    pub page: Option<ResearchPage>,
}
pub(super) fn refresh_model(world: &mut World, visible: bool) {
    if !world.contains_resource::<ResearchDisplay>() {
        return;
    }
    let campaign = synchronize_access(world);
    resolve_outcome(world);
    let page = visible.then(|| capture_world(world));
    let mut display = world.resource_mut::<ResearchDisplay>();
    if display.explicit_campaign != campaign {
        display.explicit_campaign = campaign;
    }
    if display.page != page {
        display.page = page;
    }
}
#[derive(Component)]
pub(super) struct WalletText;
pub(super) fn refresh_wallet(
    display: Option<Res<ResearchDisplay>>,
    prefs: Res<Preferences>,
    mut wallet: Query<&mut Text, With<WalletText>>,
) {
    let balance = display.and_then(|d| d.page.as_ref().and_then(|p| p.balance));
    let shown = balance
        .map(|v| money(prefs.language, v))
        .unwrap_or_else(|| "–".into());
    for mut text in &mut wallet {
        if text.0 != shown {
            text.0.clone_from(&shown);
        }
    }
}
fn feedback_text(l: LocalLanguage, r: ResearchReceipt) -> String {
    let what = node_label(l, r.request.target);
    match r.status {
        PurchaseStatus::Purchased => format!(
            "{} · {what} · {} {}",
            tr(l, "Bestätigt", "Confirmed"),
            tr(l, "Abbuchung", "Charged"),
            money(l, r.charged)
        ),
        PurchaseStatus::AlreadyOwned => format!(
            "{} · {what}",
            tr(
                l,
                "Bereits im Team erworben; keine neue Abbuchung",
                "Already owned by team; no new charge"
            )
        ),
        PurchaseStatus::MissingPrerequisite | PurchaseStatus::OutOfSequence => {
            tr(l, "Host: Voraussetzung fehlt", "Host: prerequisite missing").into()
        }
        PurchaseStatus::InsufficientFunds => tr(
            l,
            "Host: Teamgeld reicht nicht",
            "Host: insufficient team funds",
        )
        .into(),
        PurchaseStatus::Unauthorized => {
            tr(l, "Host: nicht berechtigt", "Host: not authorized").into()
        }
        PurchaseStatus::InvalidTarget | PurchaseStatus::InvalidPrice => {
            tr(l, "Host: ungültiges Angebot", "Host: invalid offer").into()
        }
        PurchaseStatus::InvalidSequence
        | PurchaseStatus::StaleOrder
        | PurchaseStatus::LedgerDuplicate => tr(
            l,
            "Host: Auftrag nicht erneut gebucht",
            "Host: order was not charged again",
        )
        .into(),
    }
}

#[derive(Component)]
struct RankGrid;
fn columns(width: Option<f32>) -> usize {
    let width = width.filter(|w| w.is_finite() && *w > 0.).unwrap_or(260.);
    if width >= 3. * 216. + 16. {
        3
    } else if width >= 2. * 216. + 8. {
        2
    } else {
        1
    }
}
fn tracks(n: usize) -> Vec<RepeatedGridTrack> {
    vec![GridTrack::flex(1.); n]
}
fn reflow(mut grids: Query<(&ComputedNode, &mut Node), With<RankGrid>>) {
    for (measured, mut node) in &mut grids {
        // Inner physical width converted to actual logical pixels, after
        // Lunex/Bevy layout. The enclosing fieldbook controls viewport/scroll.
        let w = measured.size().x * measured.inverse_scale_factor();
        let wanted = tracks(columns(Some(w)));
        if node.grid_template_columns != wanted {
            node.grid_template_columns = wanted;
        }
    }
}

fn tr(l: LocalLanguage, de: &'static str, en: &'static str) -> &'static str {
    l.text(de, en)
}
fn title(l: LocalLanguage, t: ResearchTrack) -> &'static str {
    match t {
        ResearchTrack::Thermodynamics => tr(l, "Thermodynamik", "Thermodynamics"),
        ResearchTrack::Geology => tr(l, "Geologie", "Geology"),
        ResearchTrack::Engineering => tr(l, "Maschinenbau", "Engineering"),
        ResearchTrack::Robotics => tr(l, "Robotik", "Robotics"),
        ResearchTrack::Plasma => tr(l, "Plasmatechnologie", "Plasma technology"),
    }
}
fn detail(l: LocalLanguage, t: ResearchTrack) -> &'static str {
    // Semantic names from ResearchEffects; this is a frozen rule preview,
    // not a claim that the actual gameplay consumers are already plugged in.
    match t {
        ResearchTrack::Thermodynamics => tr(l, "Wärmeangebot", "Heat input"),
        ResearchTrack::Geology => tr(
            l,
            "Scanner-Reichweite · direkter Materialertrag",
            "Scanner range · direct material income",
        ),
        ResearchTrack::Engineering => tr(
            l,
            "Tank-/Speicherkapazität & Antriebseffizienz",
            "Storage capacity & drive efficiency",
        ),
        ResearchTrack::Robotics => tr(
            l,
            "Autonome Routen-/Arbeitsablaufeffizienz",
            "Autonomous route efficiency",
        ),
        ResearchTrack::Plasma => tr(l, "Plasma-Schmelzprozess", "Plasma melting process"),
    }
}
fn roman(rank: u8) -> &'static str {
    match rank {
        1 => "I",
        2 => "II",
        3 => "III",
        _ => "–",
    }
}
fn node_label(l: LocalLanguage, n: ResearchNode) -> String {
    format!("{} {}", title(l, n.track), roman(n.level))
}
/// Keep exact shortest decimal of the quoted f64. Ordinary integer/cent
/// prices have two fractional places, a custom profile's extra fractional
/// precision is never silently rounded to a different displayed price.
fn money(l: LocalLanguage, v: f64) -> String {
    if !v.is_finite() || v < 0. {
        return "–".into();
    }
    let repr = v.to_string();
    let (whole, frac) = repr.split_once('.').unwrap_or((&repr, ""));
    let sep = if l == LocalLanguage::De { '.' } else { ',' };
    let decimal = if l == LocalLanguage::De { ',' } else { '.' };
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i != 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out.push(decimal);
    out.push_str(frac);
    if frac.len() < 2 {
        out.extend(std::iter::repeat_n('0', 2 - frac.len()));
    }
    out
}
fn factor(l: LocalLanguage, v: f64) -> String {
    if !v.is_finite() || v <= 0. {
        return "–".into();
    }
    let repr = v.to_string();
    format!(
        "×{}",
        if l == LocalLanguage::De {
            repr.replace('.', ",")
        } else {
            repr
        }
    )
}
fn status_text(l: LocalLanguage, s: Availability) -> &'static str {
    match s {
        Availability::Ready => tr(l, "Bereit zur Forschung", "Ready to research"),
        Availability::Owned => tr(l, "Freigeschaltet", "Unlocked"),
        Availability::PreviousRank => tr(l, "Vorgängerrang erforderlich", "Previous rank required"),
        Availability::MissingPrerequisite => tr(l, "Voraussetzung fehlt", "Missing prerequisite"),
        Availability::Funds => tr(l, "Teamgeld reicht nicht", "Insufficient team funds"),
        Availability::Invalid => tr(l, "Ungültiger Forschungsrang", "Invalid research rank"),
        Availability::PendingThis => tr(l, "Wartet auf Bestätigung", "Awaiting confirmation"),
        Availability::PendingOther => {
            tr(l, "Andere Forschung wartet", "Another request is pending")
        }
        Availability::ServiceUnavailable => tr(
            l,
            "Kauf momentan nicht verfügbar",
            "Purchase currently unavailable",
        ),
    }
}
fn label(p: &mut ChildSpawnerCommands, text: impl Into<String>, role: TypeRole) {
    theme::label_color(p, text, role, INK);
}
fn soft(p: &mut ChildSpawnerCommands, text: impl Into<String>) {
    theme::label_color(p, text, TypeRole::Caption, SECONDARY);
}
fn box_node(
    p: &mut ChildSpawnerCommands,
    fill: Color,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn((
        Node {
            width: percent(100.),
            min_width: px(0.),
            max_width: percent(100.),
            padding: px(10.).all(),
            row_gap: px(6.),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::px(5., 5., 5., 5.),
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(SECONDARY),
    ))
    .with_children(content);
}
fn image(p: &mut ChildSpawnerCommands, handle: &Handle<Image>, size: f32) {
    p.spawn((
        ImageNode::new(handle.clone()),
        Pickable::IGNORE,
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn progress_rail(p: &mut ChildSpawnerCommands, rank: u8, l: LocalLanguage) {
    p.spawn((
        Node {
            width: percent(100.),
            height: px(8.),
            align_items: AlignItems::Stretch,
            column_gap: px(3.),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|rail| {
        for i in 1..=3 {
            rail.spawn((
                Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    height: percent(100.),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::px(3., 3., 3., 3.),
                    ..default()
                },
                BackgroundColor(if i <= rank {
                    SECONDARY
                } else if i == rank + 1 {
                    APRICOT
                } else {
                    PAPER_DIM
                }),
                BorderColor::all(SECONDARY),
                Pickable::IGNORE,
            ));
        }
    });
    soft(
        p,
        format!(
            "{} {rank}/3",
            tr(l, "Ränge freigeschaltet:", "Ranks unlocked:")
        ),
    );
}
fn buy_button(p: &mut ChildSpawnerCommands, rank: &RankView, l: LocalLanguage) {
    let enabled = rank.status == Availability::Ready;
    let style = if enabled {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Quiet
    };
    let node = rank.quote.node;
    let mut child = p.spawn((
        Button,
        ResearchBuy(node),
        WidgetKey(format!("research:{}:{}", node.track.key(), node.level)),
        theme::button_node(style),
    ));
    if enabled {
        child.insert(TabIndex(0));
    } else {
        child.insert(InteractionDisabled);
    }
    child.with_children(|b| {
        theme::button_content(
            b,
            if enabled {
                format!(
                    "{} {}",
                    tr(l, "Rang erforschen", "Research rank"),
                    roman(node.level)
                )
            } else {
                match rank.status {
                    Availability::Owned => tr(l, "Gesichert", "Unlocked").into(),
                    Availability::PendingThis | Availability::PendingOther => {
                        tr(l, "Wartet", "Pending").into()
                    }
                    _ => tr(l, "Gesperrt", "Locked").into(),
                }
            },
            None,
            style,
        )
    });
}
fn rank_card(p: &mut ChildSpawnerCommands, rank: &RankView, l: LocalLanguage) {
    let q = &rank.quote;
    let fill = match rank.status {
        Availability::Owned => MINT,
        Availability::Ready | Availability::PendingThis => PAPER,
        Availability::Funds => ERROR_PAPER,
        _ => PAPER_DIM,
    };
    box_node(p, fill, |card| {
        label(
            card,
            format!("{} {}", tr(l, "Rang", "Rank"), roman(q.node.level)),
            TypeRole::Heading,
        );
        theme::label_color(
            card,
            status_text(l, rank.status),
            TypeRole::Caption,
            if matches!(
                rank.status,
                Availability::Funds
                    | Availability::MissingPrerequisite
                    | Availability::PreviousRank
            ) {
                RUST
            } else {
                SECONDARY
            },
        );
        if let Some(target) = q.target_factor {
            let current = factor(l, q.current_factor);
            let dest = factor(l, target);
            if rank.status == Availability::Owned {
                label(
                    card,
                    format!("{} {dest}", tr(l, "Rangfaktor", "Rank factor")),
                    TypeRole::Metric,
                );
                soft(
                    card,
                    format!("{} {current}", tr(l, "Aktueller Pfad", "Current path")),
                );
            } else {
                label(card, format!("{current} → {dest}"), TypeRole::Metric);
                soft(card, tr(l, "Aktuell → Zielrang", "Current → target rank"));
            }
        }
        let price = q.price.map(|v| money(l, v)).unwrap_or_else(|| "–".into());
        label(
            card,
            format!("{}: {price}", tr(l, "Rangpreis", "Rank cost")),
            TypeRole::Metric,
        );
        soft(card, tr(l, "Voraussetzungen", "Prerequisites"));
        if q.prerequisites.is_empty() {
            soft(card, tr(l, "Keine", "None"));
        }
        for &need in &q.prerequisites {
            let unlocked = !q.missing.contains(&need);
            theme::label_color(
                card,
                format!(
                    "{} · {}",
                    if unlocked {
                        tr(l, "Erfüllt", "Met")
                    } else {
                        tr(l, "Fehlt", "Missing")
                    },
                    node_label(l, need)
                ),
                TypeRole::Caption,
                if unlocked { SECONDARY } else { RUST },
            );
        }
        buy_button(card, rank, l);
    });
}
fn path(
    p: &mut ChildSpawnerCommands,
    track: &ResearchPathView,
    l: LocalLanguage,
    art: Option<&ResearchArt>,
    width: Option<f32>,
) {
    // Paper fieldbook bands group the three ranks per path. Cross-track
    // links are textual *actual prerequisite* chips, never invented arrows.
    p.spawn((
        Node {
            width: percent(100.),
            max_width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(8.),
            padding: UiRect::axes(px(4.), px(10.)),
            border: UiRect {
                bottom: px(1.),
                ..default()
            },
            ..default()
        },
        BorderColor::all(SECONDARY),
    ))
    .with_children(|lane| {
        lane.spawn(theme::row_node()).with_children(|row| {
            if let Some(a) = art.filter(|a| a.loaded) {
                image(row, &a.tracks[track.track.index()], 48.);
            }
            row.spawn(Node {
                min_width: px(0.),
                flex_grow: 1.,
                flex_basis: px(132.),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                ..default()
            })
            .with_children(|copy| {
                label(copy, title(l, track.track), TypeRole::Heading);
                soft(copy, detail(l, track.track));
                label(
                    copy,
                    format!(
                        "{} {}",
                        tr(l, "Profilfaktor", "Profile factor"),
                        factor(l, track.factor)
                    ),
                    TypeRole::Metric,
                );
            });
        });
        progress_rail(lane, track.rank, l);
        lane.spawn((
            RankGrid,
            Node {
                display: Display::Grid,
                width: percent(100.),
                min_width: px(0.),
                max_width: percent(100.),
                grid_template_columns: tracks(columns(width)),
                row_gap: px(8.),
                column_gap: px(8.),
                ..default()
            },
        ))
        .with_children(|ranks| {
            for rank in &track.ranks {
                rank_card(ranks, rank, l);
            }
        });
    });
}

/// Actual build path inside the existing scrollable Cozy/Lunex fieldbook.
/// Outer panel/back/tab ownership belongs to the root session adapter.
pub fn build_tree(
    p: &mut ChildSpawnerCommands,
    page: &ResearchPage,
    l: LocalLanguage,
    art: Option<&ResearchArt>,
    width: Option<f32>,
) {
    label(
        p,
        tr(l, "Forschungsjournal", "Research journal"),
        TypeRole::Display,
    );
    soft(
        p,
        tr(
            l,
            "Fünf Forschungswege · gemeinsames Teamgeld · je drei Ränge",
            "Five research paths · shared team funds · three ranks each",
        ),
    );
    if page.paths.is_empty() {
        box_node(p, PAPER, |c| {
            label(
                c,
                tr(
                    l,
                    "Diese Welt hat noch kein bestätigtes Kampagnen-Forschungsprofil.",
                    "This world has no confirmed campaign research profile.",
                ),
                TypeRole::Body,
            )
        });
        return;
    }
    box_node(p, MINT, |wallet| {
        wallet.spawn(theme::row_node()).with_children(|r| {
            if let Some(a) = art.filter(|a| a.loaded) {
                image(r, &a.wallet, 32.);
            }
            r.spawn(Node {
                flex_direction: FlexDirection::Column,
                min_width: px(0.),
                flex_grow: 1.,
                ..default()
            })
            .with_children(|values| {
                soft(values, tr(l, "Teamgeld", "Team funds"));
                values.spawn((
                    WalletText,
                    Text::new(
                        page.balance
                            .map(|v| money(l, v))
                            .unwrap_or_else(|| "–".into()),
                    ),
                    TextFont::from_font_size(TypeRole::Heading.size()),
                    TextColor(INK),
                    TypeRole::Heading,
                    Pickable::IGNORE,
                ));
                soft(
                    values,
                    format!(
                        "{} {}/15",
                        tr(l, "Ränge freigeschaltet:", "Ranks unlocked:"),
                        page.owned
                    ),
                );
            });
        });
        if let Some(profile) = &page.profile_id {
            soft(
                wallet,
                format!(
                    "{}: {profile}",
                    tr(l, "Eingefrorenes Profil", "Frozen profile")
                ),
            );
        }
        if !page.purchasing_enabled {
            theme::label_color(
                wallet,
                tr(
                    l,
                    "Kaufanschluss derzeit nicht verfügbar",
                    "Purchase service currently unavailable",
                ),
                TypeRole::Body,
                RUST,
            );
        }
        if let Some(r) = page.feedback {
            label(wallet, feedback_text(l, r), TypeRole::Body);
        }
        if let Some(target) = page.pending {
            label(
                wallet,
                format!(
                    "{}: {}",
                    tr(
                        l,
                        "Wartet auf echte Host-Bestätigung",
                        "Awaiting actual host confirmation"
                    ),
                    node_label(l, target)
                ),
                TypeRole::Body,
            );
        }
        soft(
            wallet,
            tr(
                l,
                "Preise und Faktoren gelten laut gespeichert gewähltem Profil. Der Host prüft und bucht erneut.",
                "Prices and factors come from the frozen selected profile. The host revalidates and charges.",
            ),
        );
    });
    for track in &page.paths {
        path(p, track, l, art, width);
    }
}

pub struct ResearchUiPlugin;
impl Plugin for ResearchUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ResearchUiAccess>()
            .init_resource::<ResearchPending>()
            .init_resource::<ResearchArt>()
            .init_resource::<ResearchFeedback>()
            .init_resource::<ResearchDisplay>()
            .add_observer(activate)
            .add_systems(Startup, load_art)
            .add_systems(PostUpdate, reflow.after(UiSystems::Layout));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, campaign::CampaignSettings},
        economy::{
            ledger::LedgerPlugin,
            research::{PurchaseStatus, ResearchRequest},
        },
        game::home_base::spawn_for,
        session::{
            self, Players, Role, RoundInfo, SessionPlugin,
            types::{OrderId, PlayerId},
        },
    };
    use bevy::{
        ecs::{message::Messages, system::RunSystemOnce},
        state::app::StatesPlugin,
    };
    fn config(compact: bool) -> CampaignSettings {
        CampaignSettings::parse_fragment(if compact {
            include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")
        } else {
            include_str!("../../assets/campaign-profiles/standard.toml")
        })
        .unwrap()
    }
    fn authority(budget: f64) -> (Ledger, Players) {
        let (mut b, _) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        b.welt.radius_m = 100.;
        b.welt.hex_ziel_m2 = 100.;
        b.wirtschaft.startgeld = budget + b.werkzeuge["atem"].preis;
        b.validate().unwrap();
        let mut a = App::new();
        a.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, LedgerPlugin));
        let w = a.world_mut();
        session::begin_session(w, Role::Host, PlayerId::HOST, b, 42);
        assert_eq!(w.resource::<RoundInfo>().seed, 42);
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let pose = spawn_for(w, id);
            w.resource_mut::<Players>().join(id, pose);
        }
        (
            w.remove_resource::<Ledger>().unwrap(),
            w.remove_resource::<Players>().unwrap(),
        )
    }
    fn page_node(w: &mut World, target: ResearchNode) -> Entity {
        w.query::<(Entity, &ResearchBuy)>()
            .iter(w)
            .find_map(|(e, n)| (n.0 == target).then_some(e))
            .unwrap()
    }
    fn drain(w: &mut World) -> Vec<ResearchPurchaseIntent> {
        w.resource_mut::<Messages<ResearchPurchaseIntent>>()
            .drain()
            .collect()
    }
    #[test]
    fn e128_ui_quotes_are_exact_for_all_five_paths_and_both_profiles() {
        let (ledger, players) = authority(5000.);
        for compact in [false, true] {
            let c = config(compact);
            let mut s = ResearchState::from_frozen(&c).unwrap();
            let mut ledger = ledger.clone();
            let access = ResearchUiAccess { enabled: true };
            let page = ResearchPage::capture(Some(&s), Some(&ledger), access, None);
            assert_eq!(page.paths.len(), 5);
            assert_eq!(page.paths.iter().map(|p| p.ranks.len()).sum::<usize>(), 15);
            assert_eq!(page.balance, Some(ledger.money));
            assert_eq!(page.profile_id.as_deref(), Some(c.profil_id.as_str()));
            let target = ResearchNode::new(ResearchTrack::Thermodynamics, 1);
            let quoted = s.quote(&ledger, target);
            for rank in page.paths.iter().flat_map(|p| &p.ranks) {
                assert_eq!(rank.quote, s.quote(&ledger, rank.quote.node));
                assert!(rank.quote.price.is_some_and(|p| p > 0.));
                assert!(rank.quote.target_factor.is_some());
            }
            assert_eq!(quoted.status, QuoteStatus::Ready);
            let receipt = s.purchase(
                &mut ledger,
                Role::Host,
                &players,
                ResearchRequest {
                    target,
                    order: OrderId {
                        player: PlayerId::HOST,
                        seq: 1,
                    },
                },
            );
            assert_eq!(receipt.status, PurchaseStatus::Purchased);
            assert_eq!(receipt.charged, quoted.price.unwrap());
            assert_eq!(receipt.factor, quoted.target_factor.unwrap());
            let actual = ResearchPage::capture(Some(&s), Some(&ledger), access, None);
            assert_eq!(actual.owned, 1);
            assert_eq!(actual.paths[0].rank, 1);
            assert_eq!(actual.paths[0].factor, receipt.factor);
            assert_eq!(actual.paths[0].ranks[0].status, Availability::Owned);
            assert_eq!(actual.balance, Some(ledger.money));
        }
    }

    #[test]
    fn e128_ui_native_buttons_emit_only_typed_intent_and_recheck_authority_quote() {
        use ResearchTrack::*;
        let (ledger, players) = authority(5000.);
        let original = ledger.money;
        let s = ResearchState::from_frozen(&config(false)).unwrap();
        let mut a = App::new();
        a.add_plugins(ResearchUiPlugin)
            .add_message::<ResearchPurchaseIntent>()
            .init_resource::<ResearchPurchaseOutcomes>()
            .insert_resource(FrozenCampaignProfile::freeze(config(false)).unwrap())
            .insert_resource(s)
            .insert_resource(ledger)
            .insert_resource(Role::Host)
            .insert_resource(LocalPlayer(PlayerId::HOST))
            .insert_resource(players.clone())
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(InputMode::Shop)
            .insert_resource(SnapshotEpoch(4))
            .insert_resource(ResearchUiAccess { enabled: true });
        let p = capture_world(a.world());
        let w = a.world_mut();
        w.run_system_once(move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|c| build_tree(c, &p, LocalLanguage::En, None, Some(900.)));
        })
        .unwrap();
        assert_eq!(w.query::<&ResearchBuy>().iter(w).count(), 15);
        let ready = ResearchNode::new(Thermodynamics, 1);
        let locked = ResearchNode::new(Plasma, 1);
        let ready_e = page_node(w, ready);
        let locked_e = page_node(w, locked);
        assert!(w.get::<Button>(ready_e).is_some());
        assert!(w.get::<TabIndex>(ready_e).is_some());
        assert!(w.get::<InteractionDisabled>(ready_e).is_none());
        assert!(w.get::<InteractionDisabled>(locked_e).is_some());
        assert!(w.get::<TabIndex>(locked_e).is_none());
        w.trigger(Activate { entity: locked_e });
        assert!(drain(w).is_empty());
        w.trigger(Activate { entity: ready_e });
        w.trigger(Activate { entity: ready_e }); // user/controller repeated activation
        let sent = drain(w);
        assert_eq!(sent.len(), 1);
        let intent = sent[0];
        assert_eq!(intent.target, ready);
        assert_eq!(intent.epoch, 4);
        assert_eq!(w.resource::<Ledger>().money, original);
        assert_eq!(
            w.resource::<ResearchState>().rank(Thermodynamics),
            0,
            "UI never unlocks"
        );
        let p = capture_world(w);
        assert_eq!(p.paths[0].ranks[0].status, Availability::PendingThis);
        assert_eq!(p.paths[1].ranks[0].status, Availability::PendingOther);
        // Only a real host purchase of the exact intent changes state and
        // charges. The mock adapter here supplies the existing trusted order
        // type, *not* an invented client authority or string.
        let receipt = w.resource_scope(|w, mut state: Mut<ResearchState>| {
            let mut ledger = w.resource_mut::<Ledger>();
            state.purchase(
                &mut ledger,
                Role::Host,
                &players,
                ResearchRequest {
                    target: intent.target,
                    order: OrderId {
                        player: PlayerId::HOST,
                        seq: 1,
                    },
                },
            )
        });
        assert_eq!(receipt.status, PurchaseStatus::Purchased);
        assert!(
            !w.resource_mut::<ResearchPending>()
                .finish(ResearchPurchaseIntent {
                    token: intent.token + 1,
                    ..intent
                })
        );
        assert!(w.resource_mut::<ResearchPending>().finish(intent));
        assert_eq!(w.resource::<Ledger>().money, original - receipt.charged);
        assert_eq!(
            capture_world(w).paths[0].ranks[0].status,
            Availability::Owned
        );
        // Old still-mounted button is checked against the *current* quote.
        w.trigger(Activate { entity: ready_e });
        assert!(drain(w).is_empty());
        let geology = page_node(w, ResearchNode::new(Geology, 1));
        w.resource_mut::<ResearchUiAccess>().enabled = false;
        w.trigger(Activate { entity: geology });
        assert!(drain(w).is_empty());
        w.resource_mut::<ResearchUiAccess>().enabled = true;
        w.insert_resource(InputMode::Play);
        w.trigger(Activate { entity: geology });
        assert!(drain(w).is_empty());
        w.insert_resource(InputMode::Shop);
        w.trigger(Activate { entity: geology });
        let second = drain(w).pop().unwrap();
        w.resource_mut::<SnapshotEpoch>().0 = 5;
        w.run_system_once(invalidate_pending).unwrap();
        assert!(w.resource::<ResearchPending>().waiting(5).is_none());
        w.trigger(Activate { entity: geology });
        let third = drain(w).pop().unwrap();
        assert_ne!(third.token, second.token);
        assert!(
            !w.resource_mut::<ResearchPending>().finish(second),
            "late previous epoch cannot acknowledge"
        );
        assert!(w.resource_mut::<ResearchPending>().finish(third));
    }
    #[test]
    fn e128_ui_actual_locale_nodes_responsive_grids_unavailable_and_assets() {
        let (ledger, _) = authority(0.);
        let s = ResearchState::from_frozen(&config(false)).unwrap();
        for (lang, width) in [
            (LocalLanguage::De, Some(170.)),
            (LocalLanguage::En, Some(960.)),
            (LocalLanguage::De, None),
        ] {
            let page = ResearchPage::capture(
                Some(&s),
                Some(&ledger),
                ResearchUiAccess { enabled: true },
                None,
            );
            let mut w = World::new();
            w.run_system_once(move |mut c: Commands| {
                c.spawn(Node::default())
                    .with_children(|child| build_tree(child, &page, lang, None, width));
            })
            .unwrap();
            let cols = columns(width);
            assert_eq!(
                w.query_filtered::<&Node, With<RankGrid>>().iter(&w).count(),
                5
            );
            assert!(
                w.query_filtered::<&Node, With<RankGrid>>()
                    .iter(&w)
                    .all(|n| n.grid_template_columns.len() == cols)
            );
            assert_eq!(
                w.query_filtered::<Entity, (With<ResearchBuy>, With<InteractionDisabled>)>()
                    .iter(&w)
                    .count(),
                15
            );
            let texts = w
                .query::<&Text>()
                .iter(&w)
                .map(|t| t.0.as_str())
                .collect::<Vec<_>>();
            assert!(texts.contains(&tr(lang, "Forschungsjournal", "Research journal")));
            assert!(texts.contains(&tr(
                lang,
                "Teamgeld reicht nicht",
                "Insufficient team funds"
            )));
            assert!(texts.iter().any(|t| t.contains(&node_label(
                lang,
                ResearchNode::new(ResearchTrack::Thermodynamics, 1)
            ))));
            assert!(texts.contains(&title(lang, ResearchTrack::Plasma)));
            assert!(!texts.iter().any(|t| t.contains("NaN")));
        }
        let empty = ResearchPage::capture(None, None, ResearchUiAccess { enabled: true }, None);
        assert!(empty.balance.is_none() && empty.paths.is_empty());
        let mut world = World::new();
        world
            .run_system_once(move |mut c: Commands| {
                c.spawn(Node::default()).with_children(|panel| {
                    build_tree(panel, &empty, LocalLanguage::En, None, None)
                });
            })
            .unwrap();
        assert_eq!(world.query::<&ResearchBuy>().iter(&world).count(), 0);
        assert!(
            world
                .query::<&Text>()
                .iter(&world)
                .any(|t| t.0.contains("no confirmed campaign research profile"))
        );

        assert_eq!(columns(Some(f32::NAN)), 1);
        assert_eq!(money(LocalLanguage::De, 1234.125), "1.234,125");
        assert_eq!(money(LocalLanguage::En, 1234.125), "1,234.125");
        assert_eq!(factor(LocalLanguage::En, 1.17), "×1.17");
        for rel in TRACK_ART.into_iter().chain([WALLET_ART]) {
            assert!(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets")
                    .join(rel)
                    .is_file(),
                "missing accepted Cozy icon {rel}"
            );
        }
    }

    #[test]
    fn e128_ui_width_and_exact_decimal_display() {
        assert_eq!(columns(None), 1);
        assert_eq!(columns(Some(f32::NAN)), 1);
        assert_eq!(columns(Some(170.)), 1);
        assert_eq!(columns(Some(460.)), 2);
        assert_eq!(columns(Some(960.)), 3);
        assert_eq!(money(LocalLanguage::De, 1234.125), "1.234,125");
        assert_eq!(money(LocalLanguage::En, 1234.125), "1,234.125");
        assert_eq!(money(LocalLanguage::En, 100.), "100.00");
        assert_eq!(money(LocalLanguage::De, 0.01), "0,01");
        assert_eq!(money(LocalLanguage::En, f64::INFINITY), "–");
        assert_eq!(factor(LocalLanguage::De, 1.17), "×1,17");
        assert_eq!(factor(LocalLanguage::En, 1.17), "×1.17");
    }
}
