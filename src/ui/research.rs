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
        theme::{self, ButtonCaption, ButtonStyle, TypeRole},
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
/// Local reading/navigation preference; not a research request or an unlock.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct PathChoice(ResearchTrack);
#[derive(Resource, Default)]
struct PathSelection(Option<(u64, ResearchTrack)>);
impl PathSelection {
    fn current(&self, epoch: u64) -> ResearchTrack {
        self.0
            .filter(|(e, _)| *e == epoch)
            .map_or(ResearchTrack::Thermodynamics, |(_, t)| t)
    }
}
fn select_path(
    event: On<Activate>,
    paths: Query<&PathChoice, Without<InteractionDisabled>>,
    epoch: Option<Res<SnapshotEpoch>>,
    game: Option<Res<State<GameState>>>,
    mode: Option<Res<InputMode>>,
    profile: Option<Res<FrozenCampaignProfile>>,
    state: Option<Res<ResearchState>>,
    mut selection: ResMut<PathSelection>,
    mut signals: Option<ResMut<UiSignals>>,
) {
    let (Ok(path), Some(epoch), Some(profile), Some(state)) =
        (paths.get(event.entity), epoch, profile, state)
    else {
        return;
    };
    if game.as_ref().is_none_or(|g| *g.get() != GameState::Playing)
        || !matches!(mode.as_deref(), Some(InputMode::Menu | InputMode::Shop))
        || !matches_profile(&state, &profile)
    {
        return;
    }
    if selection.current(epoch.0) != path.0 {
        selection.0 = Some((epoch.0, path.0));
        if let Some(signals) = signals.as_deref_mut() {
            signals.emit(UiSignal::Activate);
        }
    }
}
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
    pub selected: Option<ResearchTrack>,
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
                selected: None,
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
            selected: Some(ResearchTrack::Thermodynamics),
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
    if !page.paths.is_empty() {
        if let (Some(epoch), Some(selection)) = (epoch, world.get_resource::<PathSelection>()) {
            page.selected = Some(selection.current(epoch));
        }
    }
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
#[derive(Component)]
pub(super) struct NeededMoney(ResearchNode);
fn deficit_text(l: LocalLanguage, rank: &RankView, balance: Option<f64>) -> String {
    if rank.status != Availability::Funds {
        return String::new();
    }
    let Some(missing) = rank
        .quote
        .price
        .zip(balance)
        .map(|(price, money)| price - money)
        .filter(|n| n.is_finite() && *n > 0.)
    else {
        return String::new();
    };
    format!(
        "{} {}",
        tr(l, "Es fehlen:", "Still needed:"),
        money(l, missing)
    )
}
pub(super) fn refresh_wallet(
    display: Option<Res<ResearchDisplay>>,
    prefs: Res<Preferences>,
    mut wallet: Query<&mut Text, (With<WalletText>, Without<NeededMoney>)>,
    mut deficits: Query<(&NeededMoney, &mut Text), Without<WalletText>>,
) {
    let page = display.as_ref().and_then(|d| d.page.as_ref());
    let balance = page.and_then(|p| p.balance);
    let shown = balance
        .map(|v| money(prefs.language, v))
        .unwrap_or_else(|| "–".into());
    for mut text in &mut wallet {
        if text.0 != shown {
            text.0.clone_from(&shown);
        }
    }
    // Use the already confirmed page/quote, not a local second quote or a
    // shape-key money field. A per-tick balance change keeps focus/scroll.
    for (target, mut text) in &mut deficits {
        let current = page
            .and_then(|p| {
                p.paths
                    .iter()
                    .flat_map(|t| &t.ranks)
                    .find(|rank| rank.quote.node == target.0)
            })
            .map_or_else(String::new, |rank| {
                deficit_text(prefs.language, rank, balance)
            });
        if text.0 != current {
            text.0 = current;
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
#[derive(Component)]
struct PickerGrid;
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TrackLane {
    track: ResearchTrack,
    selected: bool,
}
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TrackProgressCell {
    node: ResearchNode,
    status: Availability,
}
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
fn reflow(mut grids: Query<(&ComputedNode, &mut Node), Or<(With<RankGrid>, With<PickerGrid>)>>) {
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
    // Actual existing prospective game consumers; don't promise garage parts,
    // bonus credit for old removed ice, or a full machine speed multiplier.
    match t {
        ResearchTrack::Thermodynamics => tr(
            l,
            "Normale Schmelzwärme (ohne Plasma)",
            "Ordinary melting heat (not plasma)",
        ),
        ResearchTrack::Geology => tr(
            l,
            "Scanner-Reichweite · neuer direkter Materialertrag",
            "Scanner range · new direct material income",
        ),
        ResearchTrack::Engineering => tr(
            l,
            "Mehr Tank-/Akkukapazität · geringerer Arbeitsverbrauch",
            "More tank/battery capacity · less energy per work",
        ),
        ResearchTrack::Robotics => tr(
            l,
            "Effizientere autonome Verlegefahrten",
            "More efficient autonomous repositioning",
        ),
        ResearchTrack::Plasma => tr(
            l,
            "Separater Plasma-Schmelzprozess",
            "Separate plasma melting process",
        ),
    }
}
fn meaning(l: LocalLanguage, t: ResearchTrack) -> &'static str {
    match t {
        ResearchTrack::Thermodynamics => tr(
            l,
            "Faktor auf das normale Wärmeangebot; tatsächlicher Abtrag hängt vom Eis ab.",
            "Factor on ordinary heat input; actual removal depends on the ice.",
        ),
        ResearchTrack::Geology => tr(
            l,
            "Weitere bestätigte Direktarbeit zahlt mehr; alte Auszahlungen ändern sich nicht.",
            "New confirmed direct work earns more; past payments do not change.",
        ),
        ResearchTrack::Engineering => tr(
            l,
            "Kapazität × Faktor, Arbeitsverbrauch ÷ Faktor. Garage und Teile benötigen eigene Freigaben; kein Gratis-Tanken.",
            "Capacity × factor, work demand ÷ factor. Garage and parts have separate requirements; no free refills.",
        ),
        ResearchTrack::Robotics => tr(
            l,
            "Faktor auf autonome Verlegewege; kein garantierter zusätzlicher Abtrag.",
            "Factor on autonomous repositioning; no guaranteed extra removal.",
        ),
        ResearchTrack::Plasma => tr(
            l,
            "Eigener Spielfaktor statt zusätzlicher Thermodynamik.",
            "Its own game factor, not an extra thermodynamics multiplier.",
        ),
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
fn rank_fill(status: Availability) -> Color {
    match status {
        Availability::Owned => SECONDARY,
        Availability::Ready | Availability::PendingThis => APRICOT,
        Availability::Funds => ERROR_PAPER,
        _ => PAPER_DIM,
    }
}
fn progress_rail(p: &mut ChildSpawnerCommands, track: &ResearchPathView, l: LocalLanguage) {
    p.spawn((
        Node {
            width: percent(100.),
            height: px(8.),
            align_items: AlignItems::Stretch,
            column_gap: px(4.),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|rail| {
        for rank in &track.ranks {
            rail.spawn((
                TrackProgressCell {
                    node: rank.quote.node,
                    status: rank.status,
                },
                Node {
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    height: percent(100.),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::px(4., 4., 4., 4.),
                    ..default()
                },
                BackgroundColor(rank_fill(rank.status)),
                BorderColor::all(SECONDARY),
                Pickable::IGNORE,
            ));
        }
    });
    soft(
        p,
        format!(
            "{} {}/3",
            tr(l, "Bestätigte Ränge:", "Confirmed ranks:"),
            track.rank
        ),
    );
}
fn path_order(page: &ResearchPage) -> impl Iterator<Item = &ResearchPathView> {
    let selected = page.selected;
    page.paths
        .iter()
        .filter(move |t| Some(t.track) == selected)
        .chain(page.paths.iter().filter(move |t| Some(t.track) != selected))
}
fn picker_caption(l: LocalLanguage, path: &ResearchPathView) -> String {
    let name = match path.track {
        ResearchTrack::Plasma => tr(l, "Plasma", "Plasma"),
        t => title(l, t),
    };
    let next = path.ranks.get(usize::from(path.rank)).map_or_else(
        || tr(l, "Abgeschlossen", "Complete").into(),
        |r| {
            let state = match r.status {
                Availability::Ready => tr(l, "Bereit", "Ready"),
                Availability::Funds => tr(l, "Geld fehlt", "Need funds"),
                Availability::MissingPrerequisite | Availability::PreviousRank => {
                    tr(l, "Voraussetzung", "Prerequisite")
                }
                Availability::PendingThis => tr(l, "Host prüft", "Host pending"),
                Availability::PendingOther => tr(l, "Wartet", "Pending"),
                Availability::ServiceUnavailable => tr(l, "Nur Ansicht", "View only"),
                Availability::Owned => tr(l, "Erworben", "Owned"),
                Availability::Invalid => tr(l, "Gesperrt", "Locked"),
            };
            format!("{} · {state}", roman(r.quote.node.level))
        },
    );
    format!("{name} · {}/3\n{next}", path.rank)
}
fn picker(
    p: &mut ChildSpawnerCommands,
    page: &ResearchPage,
    l: LocalLanguage,
    art: Option<&ResearchArt>,
    width: Option<f32>,
) {
    soft(
        p,
        tr(
            l,
            "Forschungsweg wählen · nur Ansicht",
            "Choose a path · view only",
        ),
    );
    p.spawn((
        PickerGrid,
        Node {
            display: Display::Grid,
            width: percent(100.),
            min_width: px(0.),
            grid_template_columns: tracks(columns(width)),
            row_gap: px(6.),
            column_gap: px(6.),
            ..default()
        },
    ))
    .with_children(|grid| {
        // Stable choices always retain canonical ordering, even if a different
        // path's detailed lane is moved first. No additional ResearchBuy.
        for path in &page.paths {
            let style = if page.selected == Some(path.track) {
                ButtonStyle::Selected
            } else {
                ButtonStyle::Quiet
            };
            let (mut n, bg, border, styled, hover) = theme::button_node(style);
            n.width = percent(100.);
            n.column_gap = px(6.);
            n.padding = UiRect::axes(px(8.), px(6.));
            grid.spawn((
                Button,
                PathChoice(path.track),
                WidgetKey(format!("research:path:{}", path.track.key())),
                TabIndex(0),
                n,
                bg,
                border,
                styled,
                hover,
            ))
            .with_children(|choice| {
                if let Some(a) = art.filter(|a| a.loaded) {
                    image(choice, &a.tracks[path.track.index()], 23.);
                }
                // Direct caption keeps the existing Cozy button tint
                // adapter effective; wrapping is intentional even for
                // a long localized name on a narrow book.
                choice.spawn((
                    Text::new(picker_caption(l, path)),
                    TextLayout::default(),
                    TextFont::from_font_size(15.),
                    TextColor(theme::INK),
                    TypeRole::Caption,
                    ButtonCaption,
                    Pickable::IGNORE,
                    theme::button_caption_node(),
                ));
            });
        }
    });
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
fn rank_card(
    p: &mut ChildSpawnerCommands,
    rank: &RankView,
    l: LocalLanguage,
    balance: Option<f64>,
) {
    let q = &rank.quote;
    let next = q.node.level == q.current_rank + 1;
    let fill = match rank.status {
        Availability::Owned => MINT,
        Availability::Ready | Availability::PendingThis => PAPER,
        Availability::Funds => ERROR_PAPER,
        _ => PAPER_DIM,
    };
    box_node(p, fill, |card| {
        card.spawn(theme::row_node()).with_children(|row| {
            label(row, roman(q.node.level), TypeRole::Heading);
            theme::label_color(
                row,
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
        });
        if let Some(target) = q.target_factor {
            let dest = factor(l, target);
            if next && rank.status != Availability::Owned {
                label(
                    card,
                    format!("{} → {dest}", factor(l, q.current_factor)),
                    TypeRole::Metric,
                );
                soft(
                    card,
                    tr(l, "Nächster Rang · Basisfaktor", "Next rank · base factor"),
                );
            } else {
                label(card, dest, TypeRole::Metric);
                soft(
                    card,
                    if rank.status == Availability::Owned {
                        tr(l, "Bestätigter Rangfaktor", "Confirmed rank factor")
                    } else {
                        tr(l, "Späterer Rangfaktor", "Future rank factor")
                    },
                );
            }
        }
        if rank.status == Availability::Owned {
            soft(
                card,
                tr(
                    l,
                    "Im Team erworben · keine neue Abbuchung",
                    "Owned by team · no new charge",
                ),
            );
        } else {
            let price = q.price.map(|v| money(l, v)).unwrap_or_else(|| "–".into());
            label(
                card,
                format!("{}: {price}", tr(l, "Rangpreis", "Rank cost")),
                TypeRole::Metric,
            );
        }
        if rank.status == Availability::Funds {
            card.spawn((
                NeededMoney(q.node),
                Text::new(deficit_text(l, rank, balance)),
                TextLayout::default(),
                TextColor(RUST),
                TextFont::from_font_size(TypeRole::Caption.size()),
                TypeRole::Caption,
                Pickable::IGNORE,
            ));
        }
        if q.prerequisites.is_empty() {
            soft(card, tr(l, "Ohne Vorbedingungen", "No prerequisites"));
        } else {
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
    selected: bool,
    balance: Option<f64>,
) {
    // Paper fieldbook bands group the three ranks per path. Cross-track
    // links are textual *actual prerequisite* chips, never invented arrows.
    p.spawn((
        TrackLane {
            track: track.track,
            selected,
        },
        Node {
            width: percent(100.),
            max_width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(6.),
            padding: UiRect::axes(px(6.), px(8.)),
            border: UiRect {
                bottom: px(1.),
                left: px(if selected { 4. } else { 0. }),
                ..default()
            },
            ..default()
        },
        BorderColor::all(if selected { RUST } else { SECONDARY }),
    ))
    .with_children(|lane| {
        if selected {
            theme::label_color(
                lane,
                tr(l, "GEWÄHLTER WEG", "SELECTED PATH"),
                TypeRole::Overline,
                RUST,
            );
        }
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
                        tr(l, "Aktueller Faktor", "Current factor"),
                        factor(l, track.factor)
                    ),
                    TypeRole::Metric,
                );
            });
        });
        progress_rail(lane, track, l);
        if selected {
            soft(lane, meaning(l, track.track));
        }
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
                rank_card(ranks, rank, l, balance);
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
    p.spawn((
        Text::new(tr(l, "Forschungsjournal", "Research journal")),
        TextFont::from_font_size(33.),
        TextColor(INK),
        TypeRole::Display,
        Pickable::IGNORE,
    ));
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
                        tr(l, "Bestätigte Teamränge:", "Confirmed team ranks:"),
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
            // Confirmation describes the actual correlated receipt, not a
            // locally guessed result based on the newly displayed rank.
            let good = matches!(
                r.status,
                PurchaseStatus::Purchased | PurchaseStatus::AlreadyOwned
            );
            theme::label_color(
                wallet,
                feedback_text(l, r),
                TypeRole::Body,
                if good { INK } else { RUST },
            );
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
                "Nur der Host bestätigt und bucht den konkreten Rang.",
                "The host alone confirms and charges the exact rank.",
            ),
        );
    });
    picker(p, page, l, art, width);
    for track in path_order(page) {
        path(
            p,
            track,
            l,
            art,
            width,
            Some(track.track) == page.selected,
            page.balance,
        );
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
            .init_resource::<PathSelection>()
            .add_observer(activate)
            .add_observer(select_path)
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
    fn e128_ui_path_picker_is_read_only_epoch_scoped_and_preserves_every_rank() {
        use ResearchTrack::*;
        let (ledger, players) = authority(5000.);
        let frozen = config(false);
        let research = ResearchState::from_frozen(&frozen).unwrap();
        let untouched = research.snapshot();
        let funds = ledger.money;
        let mut a = App::new();
        a.add_plugins(ResearchUiPlugin)
            .add_message::<ResearchPurchaseIntent>()
            .init_resource::<ResearchPurchaseOutcomes>()
            .insert_resource(FrozenCampaignProfile::freeze(frozen).unwrap())
            .insert_resource(research)
            .insert_resource(ledger)
            .insert_resource(Role::Host)
            .insert_resource(LocalPlayer(PlayerId::HOST))
            .insert_resource(players)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(InputMode::Shop)
            .insert_resource(SnapshotEpoch(4))
            .insert_resource(ResearchUiAccess { enabled: true });
        let initial = capture_world(a.world());
        assert_eq!(initial.selected, Some(Thermodynamics));
        let w = a.world_mut();
        w.run_system_once(move |mut c: Commands| {
            c.spawn(Node::default())
                .with_children(|p| build_tree(p, &initial, LocalLanguage::En, None, Some(960.)));
        })
        .unwrap();
        let picks = w
            .query::<(Entity, &PathChoice, &WidgetKey, &TabIndex)>()
            .iter(w)
            .map(|(e, p, k, i)| (p.0, e, k.0.clone(), i.0))
            .collect::<Vec<_>>();
        assert_eq!(picks.len(), 5);
        for (t, _, key, i) in &picks {
            assert_eq!(key, &format!("research:path:{}", t.key()));
            assert_eq!(*i, 0);
        }
        let entity = picks.iter().find(|p| p.0 == Engineering).unwrap().1;
        w.trigger(Activate { entity });
        let selected = capture_world(w);
        assert_eq!(selected.selected, Some(Engineering));
        assert_eq!(path_order(&selected).next().unwrap().track, Engineering);
        assert_eq!(
            selected.paths.iter().map(|p| p.track).collect::<Vec<_>>(),
            ResearchTrack::ALL.to_vec()
        );
        assert_eq!(w.query::<&ResearchBuy>().iter(w).count(), 15);
        assert!(drain(w).is_empty());
        assert_eq!(w.resource::<Ledger>().money, funds);
        assert_eq!(w.resource::<ResearchState>().snapshot(), untouched);
        let geo = picks.iter().find(|p| p.0 == Geology).unwrap().1;
        w.insert_resource(InputMode::Play);
        w.trigger(Activate { entity: geo });
        assert_eq!(capture_world(w).selected, Some(Engineering));
        w.resource_mut::<SnapshotEpoch>().0 = 5;
        assert_eq!(capture_world(w).selected, Some(Thermodynamics));
    }
    #[test]
    fn e128_ui_exact_needed_funds_and_actual_rank_progress_nodes() {
        use ResearchTrack::*;
        let (ledger, _) = authority(0.);
        let (more, _) = authority(0.01);
        let research = ResearchState::from_frozen(&config(false)).unwrap();
        let access = ResearchUiAccess { enabled: true };
        let page = ResearchPage::capture(Some(&research), Some(&ledger), access, None);
        let richer = ResearchPage::capture(Some(&research), Some(&more), access, None);
        assert_eq!(
            page.shape_key(),
            richer.shape_key(),
            "number-only changes must not remount controls"
        );
        let rank = &page.paths[0].ranks[0];
        assert_eq!(rank.status, Availability::Funds);
        assert_eq!(
            deficit_text(LocalLanguage::En, rank, page.balance),
            format!(
                "Still needed: {}",
                money(LocalLanguage::En, rank.quote.price.unwrap() - ledger.money)
            )
        );
        assert_ne!(
            deficit_text(LocalLanguage::De, rank, page.balance),
            deficit_text(LocalLanguage::De, &richer.paths[0].ranks[0], richer.balance)
        );
        assert!(
            picker_caption(
                LocalLanguage::En,
                &page.paths[ResearchTrack::Plasma.index()]
            )
            .contains("Prerequisite")
        );
        for (lang, width) in [(LocalLanguage::De, 170.), (LocalLanguage::En, 960.)] {
            let mut w = World::new();
            let page = page.clone();
            w.run_system_once(move |mut c: Commands| {
                c.spawn(Node::default())
                    .with_children(|p| build_tree(p, &page, lang, None, Some(width)));
            })
            .unwrap();
            let lanes = w
                .query::<&TrackLane>()
                .iter(&w)
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(lanes.len(), 5);
            assert_eq!(
                lanes
                    .iter()
                    .filter(|l| l.selected)
                    .map(|l| l.track)
                    .collect::<Vec<_>>(),
                vec![Thermodynamics]
            );
            assert_eq!(w.query::<&PathChoice>().iter(&w).count(), 5);
            assert_eq!(
                w.query_filtered::<&Node, With<PickerGrid>>()
                    .iter(&w)
                    .next()
                    .unwrap()
                    .grid_template_columns
                    .len(),
                columns(Some(width))
            );
            let markers = w
                .query::<(&TrackProgressCell, &BackgroundColor)>()
                .iter(&w)
                .map(|(c, b)| (*c, b.0))
                .collect::<Vec<_>>();
            assert_eq!(markers.len(), 15);
            for (marker, fill) in markers {
                assert_eq!(fill, rank_fill(marker.status));
                assert_ne!(marker.status, Availability::Owned);
                assert_ne!(marker.status, Availability::Ready);
            }
            assert!(
                w.query::<(&NeededMoney, &Text)>()
                    .iter(&w)
                    .any(|(n, t)| n.0 == ResearchNode::new(Thermodynamics, 1) && !t.0.is_empty())
            );
            // The live number-only updater touches the same real entities.
            let needed = w
                .query::<(Entity, &NeededMoney)>()
                .iter(&w)
                .find_map(|(e, n)| (n.0 == ResearchNode::new(Thermodynamics, 1)).then_some(e))
                .unwrap();
            let before = w.get::<Text>(needed).unwrap().0.clone();
            let focus_target = w
                .query::<(Entity, &PathChoice)>()
                .iter(&w)
                .find_map(|(e, p)| (p.0 == Thermodynamics).then_some(e))
                .unwrap();
            let mut focus = bevy::input_focus::InputFocus::default();
            focus.set(focus_target, bevy::input_focus::FocusCause::Navigated);
            w.insert_resource(focus);
            w.insert_resource(Preferences {
                language: lang,
                ..default()
            });
            w.insert_resource(ResearchDisplay {
                explicit_campaign: true,
                page: Some(richer.clone()),
            });
            w.run_system_once(refresh_wallet).unwrap();
            assert_ne!(before, w.get::<Text>(needed).unwrap().0);
            assert_eq!(
                w.resource::<bevy::input_focus::InputFocus>().get(),
                Some(focus_target)
            );
            assert_ne!(
                rank_fill(Availability::Funds),
                rank_fill(Availability::Ready)
            );
            assert_ne!(
                rank_fill(Availability::MissingPrerequisite),
                rank_fill(Availability::Ready)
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
