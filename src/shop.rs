//! Werkbank, mobiler Modellkatalog, Freischaltungen und Werkzeugwahl.
//!
//! Der Host verarbeitet hier nur Handwerkzeuge und deren Auswahl. Fahrzeuge,
//! Roboter, Helfer und Bauten bucht der jeweilige Fachbereich; das Fenster
//! schickt dafür nur die Action.

use crate::preferences::{LocalLanguage, Preferences};
use crate::ui::locale::{self, localized};
use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    math::DVec3,
    picking::hover::Hovered,
    prelude::*,
    sprite::{BorderRect, TextureSlicer},
    ui::{InteractionDisabled, Pressed, VisualBox},
    ui_widgets::{Activate, Button as WidgetButton, ScrollArea},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::{Balancing, ToolSettings, catalog},
    economy::ledger::{BuyError, Ledger},
    input::{
        CameraMode, InputMode, Toasts,
        gamepad::{ControlAction, ControllerContext, ControllerFrame, GamepadConfig, InputGlyphs},
    },
    menu::{
        icon_motion::{self, CueKind, IconMotionAnchor, IconMotionCues},
        illustration::icon_node,
        shop::{CatalogPreview, Quote, catalog_preview},
        theme::{self, ButtonCaption, ButtonStyle, StyledButton, TypeRole},
        widgets::{ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    net::sync::NetStatus,
    planet::grid::PlanetGrid,
    player::jetpack::{self, Jetpacks},
    session::{
        GameState, LocalPlayer, LocalPurchaseToken, Outbox, Players, ReplicateAppExt, Role,
        RoundSetup, SimSet, SnapshotEpoch, TickActions, types::*,
    },
    supply::placement::{BuildMode, Buildings},
    vehicles::fleet::{Driver, Fleet, Vehicle},
};

const START_TOOL: &str = "atem";

/// Gemeinsame Freischaltungen. Repliziert als "bestand". Stückzahlen von
/// Fahrzeugen, Robotern und Bauten stehen bei deren Fachbereich.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Inventory {
    pub tools: BTreeSet<String>,
}

/// Hostbestätigte Rückmeldung zu einem Kauf. Kurzlebig, niemals Teil eines Saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PurchaseKind {
    Buy(ItemKey),
    Upgrade(VehicleId, UpgradePath),
    Place(BuildKind),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PurchaseReceipt {
    pub seq: u32,
    pub kind: PurchaseKind,
    pub reason: Option<String>,
}
#[derive(Resource, Default, Clone, Debug, Serialize, Deserialize)]
pub struct PurchaseFeedback(pub BTreeMap<PlayerId, PurchaseReceipt>);
impl PurchaseFeedback {
    /// Im zuständigen autoritativen Fachmodul nach der tatsächlichen Prüfung/Buchung aufrufen.
    pub fn record<T, E: std::fmt::Display>(&mut self, action: &Action, result: &Result<T, E>) {
        if self
            .0
            .get(&action.player)
            .is_some_and(|receipt| receipt.seq >= action.seq)
        {
            return;
        }
        let kind = match &action.kind {
            ActionKind::Buy { item, .. } => PurchaseKind::Buy(item.clone()),
            ActionKind::Upgrade { vehicle, path } => PurchaseKind::Upgrade(*vehicle, *path),
            ActionKind::Place { kind, .. } => PurchaseKind::Place(*kind),
            _ => return,
        };
        let reason = result
            .as_ref()
            .err()
            .map(|e| e.to_string().chars().take(240).collect());
        self.0.insert(
            action.player,
            PurchaseReceipt {
                seq: action.seq,
                kind,
                reason,
            },
        );
    }
}
pub struct ShopPlugin;

impl Plugin for ShopPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Inventory>("bestand")
            .replicate_transient::<PurchaseFeedback>("kauf_resultat")
            .init_resource::<ShopUi>()
            .init_resource::<UiSignals>()
            .init_resource::<ShopOrigin>()
            .init_resource::<ShopArt>()
            .add_systems(Startup, load_shop_art)
            .add_systems(RoundSetup, setup_round)
            .add_systems(FixedUpdate, apply_tool_actions.in_set(SimSet::Systems))
            .add_systems(
                Update,
                (
                    toggle_shop,
                    choose_tool,
                    announce_unlocks,
                    sync_panel,
                    purchase_status,
                    placement_feedback,
                    scroll_catalog,
                    controller_tab,
                    refresh_panel,
                    controller_captions,
                    style_buttons,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), leave_round)
            .add_observer(on_activate);
        register_shop_paint(app);
    }
}

// ---------------------------------------------------------------- Host

fn setup_round(mut inventory: ResMut<Inventory>) {
    // Der Atem gehört beiden von Beginn an.
    inventory.tools.insert(START_TOOL.into());
}

fn apply_tool_actions(
    actions: Res<TickActions>,
    values: Res<Balancing>,
    mut inventory: ResMut<Inventory>,
    mut ledger: ResMut<Ledger>,
    mut players: ResMut<Players>,
    mut feedback: Option<ResMut<PurchaseFeedback>>,
    ice: Option<Res<crate::planet::ice::IceWorld>>,
) {
    for action in &actions.0 {
        if !players.get(action.player).is_some_and(|p| p.connected) {
            continue;
        }
        if let ActionKind::Buy { item, .. } = &action.kind
            && item.category == Category::Ausruestung
            && let Some(n) = crate::ui::ice_scanner::key_level(&item.key)
        {
            let current = crate::ui::ice_scanner::level(&inventory);
            let result = if let Some(price) = ice
                .as_ref()
                .and_then(|ice| ice.volume())
                .and_then(|volume| crate::ui::ice_scanner::price(volume, &item.key))
            {
                if n <= current {
                    Ok(())
                } else if n != current + 1 {
                    Err("Erst die vorherige Scannerstufe kaufen.")
                } else {
                    match ledger.bypass_change_detection().buy(action.order(), price) {
                        Ok(()) => {
                            ledger.set_changed();
                            inventory.tools.insert(item.key.clone());
                            Ok(())
                        }
                        Err(crate::economy::ledger::BuyError::Duplicate) => {
                            Err("Kauf wurde bereits verbucht.")
                        }
                        Err(crate::economy::ledger::BuyError::NotEnoughMoney) => {
                            Err("Nicht genug Teamgeld.")
                        }
                        Err(crate::economy::ledger::BuyError::InvalidPrice) => {
                            Err("Ungültiger Scannerpreis.")
                        }
                    }
                }
            } else {
                Err("Scanner nur in Volumenwelten verfügbar.")
            };
            if let Some(f) = feedback.as_deref_mut() {
                f.record(action, &result);
            }
            continue;
        }
        let key = match &action.kind {
            ActionKind::Buy { item, .. } if item.category == Category::Werkzeug => {
                if !values.werkzeuge.contains_key(&item.key) {
                    if let Some(f) = feedback.as_deref_mut() {
                        f.record(action, &Err::<(), _>("Unbekanntes Werkzeug."));
                    }
                    continue;
                }
                // Beim zweiten von zwei gleichzeitigen Käufen ist das Werkzeug
                // schon da: nichts abbuchen, nur ausrüsten.
                if !inventory.tools.contains(&item.key) {
                    let Some(price) = catalog::price(&values, item) else {
                        if let Some(f) = feedback.as_deref_mut() {
                            f.record(action, &Err::<(), _>("Werkzeug hat keinen gültigen Preis."));
                        }
                        continue;
                    };
                    // Abgelehnte Käufe sollen das Konto nicht erneut senden.
                    if let Err(error) = ledger.bypass_change_detection().buy(action.order(), price)
                    {
                        let reason = match error {
                            crate::economy::ledger::BuyError::Duplicate => {
                                "Kauf wurde bereits verbucht."
                            }
                            crate::economy::ledger::BuyError::NotEnoughMoney => {
                                "Nicht genug Teamgeld."
                            }
                            crate::economy::ledger::BuyError::InvalidPrice => "Ungültiger Preis.",
                        };
                        if let Some(f) = feedback.as_deref_mut() {
                            f.record(action, &Err::<(), _>(reason));
                        }
                        continue;
                    }
                    ledger.set_changed();
                    inventory.tools.insert(item.key.clone());
                }
                if let Some(f) = feedback.as_deref_mut() {
                    f.record(action, &Ok::<(), &str>(()));
                }
                &item.key
            }
            ActionKind::SelectTool(key)
                if inventory.tools.contains(key) && values.werkzeuge.contains_key(key) =>
            {
                key
            }
            _ => continue,
        };
        if players.get(action.player).is_some_and(|p| p.tool != *key)
            && let Some(player) = players.get_mut(action.player)
        {
            player.tool = key.clone();
        }
    }
}

// ---------------------------------------------------------------- Bedienung

/// Nur die lokale Herkunft der Anzeige unterscheidet Werkbank und mobilen
/// Katalog. Beide benutzen dieselben Stock-Zeilen und Host-Kaufquittungen.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShopOrigin {
    #[default]
    Mobile,
    Workbench,
}
/// E82 prüft Nähe, Fahrzeugstatus und Interaktion am echten Werkbank-Anker.
/// Diese Funktion öffnet ausschließlich denselben Shop wie B.
pub fn open_workbench(mode: &mut InputMode, origin: &mut ShopOrigin) -> bool {
    if *mode != InputMode::Play {
        return false;
    }
    *origin = ShopOrigin::Workbench;
    *mode = InputMode::Shop;
    true
}
fn toggle_shop(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut mode: ResMut<InputMode>,
    mut origin: ResMut<ShopOrigin>,
    mut signals: ResMut<UiSignals>,
    frame: Option<Res<ControllerFrame>>,
) {
    let open = frame
        .as_ref()
        .is_some_and(|f| f.play_context() && f.pressed(ControlAction::OpenShop));
    let back = frame
        .as_ref()
        .is_some_and(|f| f.context == ControllerContext::Shop && f.pressed(ControlAction::Back));
    match *mode {
        InputMode::Play if keys.just_pressed(KeyCode::KeyB) || open => {
            *origin = ShopOrigin::Mobile;
            *mode = InputMode::Shop;
            signals.emit(UiSignal::Activate);
        }
        InputMode::Shop
            if keys.just_pressed(KeyCode::KeyB) || keys.just_pressed(KeyCode::Escape) || back =>
        {
            keys.clear_just_pressed(KeyCode::Escape);
            mouse.reset(MouseButton::Left);
            *mode = InputMode::Play;
            signals.emit(UiSignal::Back);
        }
        _ => {}
    }
}

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];
const SCROLL_PIXELS_PER_STEP: f32 = 40.0;
/// So lange zählt beim Weiterdrehen der eigene Wunsch statt des Host-Stands.
const PENDING_S: f32 = 0.5;

/// Freigeschaltete Werkzeuge in Katalogreihenfolge.
fn unlocked_tools(values: &Balancing, inventory: &Inventory) -> Vec<String> {
    catalog::items(values, Category::Werkzeug)
        .into_iter()
        .map(|item| item.key)
        .filter(|key| inventory.tools.contains(key))
        .collect()
}

/// Mausrad (hoch = stärker) und 1–9 in der Reihenfolge der Freischaltungen.
fn choose_tool(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    values: Res<Balancing>,
    inventory: Res<Inventory>,
    mut outbox: ResMut<Outbox>,
    mut scrolled: Local<f32>,
    mut pending: Local<Option<(String, f32)>>,
    frame: Option<Res<ControllerFrame>>,
    epoch: Option<Res<SnapshotEpoch>>,
) {
    let player = players.get(local.0);
    if *mode != InputMode::Play
        || *camera != CameraMode::Walk
        || player.is_none_or(|p| p.vehicle.is_some())
    {
        *scrolled = 0.0;
        *pending = None;
        return;
    }
    *scrolled += match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / SCROLL_PIXELS_PER_STEP,
    };
    let mut steps = scrolled.trunc();
    *scrolled -= steps;
    if steps == 0. {
        if let Some(frame) = frame.as_ref().filter(|f| {
            f.context == ControllerContext::Walk
                && epoch.as_ref().is_some_and(|e| f.current_for(local.0, e.0))
        }) {
            steps = (frame.pressed(ControlAction::NextTool) as i8
                - frame.pressed(ControlAction::PreviousTool) as i8) as f32;
        }
    }
    let digit = DIGITS.iter().position(|key| keys.just_pressed(*key));
    if steps == 0.0 && digit.is_none() {
        return;
    }
    let now = time.elapsed_secs();
    let current = match &*pending {
        Some((key, since)) if now - since < PENDING_S => key.clone(),
        _ => player.map(|p| p.tool.clone()).unwrap_or_default(),
    };
    let tools = unlocked_tools(&values, &inventory);
    let index = digit.or_else(|| {
        let at = tools.iter().position(|key| *key == current).unwrap_or(0) as i64;
        let last = tools.len().saturating_sub(1) as i64;
        Some((at + steps as i64).clamp(0, last) as usize)
    });
    if let Some(key) = index.and_then(|i| tools.get(i))
        && *key != current
    {
        outbox.push(ActionKind::SelectTool(key.clone()));
        *pending = Some((key.clone(), now));
    }
}

/// Meldet beiden Spielern ein neu freigeschaltetes Werkzeug.
fn announce_unlocks(
    inventory: Res<Inventory>,
    mode: Res<InputMode>,
    time: Res<Time<Real>>,
    mut ui: ResMut<ShopUi>,
    mut cues: ResMut<IconMotionCues>,
    mut known: Local<BTreeSet<String>>,
    mut toasts: ResMut<Toasts>,
    local: Res<LocalPlayer>,
    scope: (Res<Role>, Res<SnapshotEpoch>),
    outbox: Res<Outbox>,
    feedback: Res<PurchaseFeedback>,
) {
    if !inventory.is_changed() {
        return;
    }
    let new: Vec<_> = inventory.tools.difference(&known).cloned().collect();
    // Mehrere auf einmal sind ein übernommener Spielstand, kein Kauf.
    if let [key] = &new[..]
        && key != START_TOOL
    {
        let notice = format!("Neu für euch beide: {}", catalog::display_name(key));
        let logical = format!("shop:tool:{key}");
        // The local authoritative receipt supplies its own confirmation below.
        // Receipts outside the shop and peer unlocks still receive their notice.
        let own_pending = ui.pending.as_ref().is_some_and(|p| {
            entry_key(&p.click) == logical
                && p.exact_receipt(&outbox, &feedback, scope.1.0, local.0, *scope.0)
                    .is_some_and(|r| r.reason.is_none())
        });
        if !own_pending {
            cues.transient(logical, CueKind::Unlock, time.elapsed_secs_f64());
            if *mode == InputMode::Shop {
                ui.unlock_notice = Some(notice);
                ui.next_refresh = 0.;
            } else {
                toasts.0.push(notice);
            }
        }
    }
    *known = inventory.tools.clone();
}

fn leave_round(
    mut mode: ResMut<InputMode>,
    mut ui: ResMut<ShopUi>,
    mut outbox: ResMut<Outbox>,
    mut toasts: ResMut<Toasts>,
) {
    if *mode == InputMode::Shop {
        *mode = InputMode::Play;
    }
    let pending = ui.pending.take();
    // Das Fenster selbst entfernt DespawnOnExit. Only a clear warning can
    // survive leaving a round; never an old assigned Action or retry.
    *ui = ShopUi::default();
    if let Some(p) = pending {
        let local_unsent =
            outbox.knows_purchase(p.token) && outbox.purchase_action(p.token).is_none();
        outbox.finish_purchase(p.token);
        if !local_unsent {
            ui.message_kind = ShopNotice::Unknown;
            ui.message = format!(
                "Vorherige Verbindung: Ausgang für {} unbekannt. Bestand prüfen; kein automatischer Wiederkauf.",
                p.title
            );
            toasts.0.push(ui.message.clone());
        }
    }
}

// ---------------------------------------------------------------- Inhalt

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Tab {
    #[default]
    Werkzeuge,
    Ausruestung,
    Fahrzeuge,
    Versorgung,
    Automatisierung,
}

const TABS: [(Tab, &str); 5] = [
    (Tab::Werkzeuge, "Werkzeuge"),
    (Tab::Ausruestung, "Ausrüstung"),
    (Tab::Fahrzeuge, "Fahrzeuge"),
    (Tab::Versorgung, "Versorgung"),
    (Tab::Automatisierung, "Automatisierung"),
];

/// Wirkung eines Knopfs.
#[derive(Clone, Debug, PartialEq)]
enum Click {
    Buy(ItemKey),
    Equip(String),
    Build(BuildMode),
    Upgrade(VehicleId, UpgradePath),
    /// `true` = auf das Feld unter dem Spieler, `false` = abberufen
    Robot(RobotId, bool),
    Driver(VehicleId, bool),
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    label: String,
    click: Click,
    /// Grund, warum der Knopf gerade ausgegraut ist
    blocked: Option<&'static str>,
}

/// Zeile der Liste. Ohne Knöpfe und Beschreibung ist sie eine Überschrift.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    title: String,
    detail: String,
    entries: Vec<Entry>,
}

impl Row {
    fn heading(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: String::new(),
            entries: Vec::new(),
        }
    }
    fn is_heading(&self) -> bool {
        self.detail.is_empty() && self.entries.is_empty()
    }
    /// Gleicher Aufbau: Texte lassen sich ohne neue Entities austauschen.
    fn same_layout(&self, other: &Self) -> bool {
        self.is_heading() == other.is_heading()
            && self.entries.len() == other.entries.len()
            && self
                .entries
                .iter()
                .zip(&other.entries)
                .all(|(a, b)| entry_key(&a.click) == entry_key(&b.click))
    }
}

/// Alles, was die Liste anzeigt.
#[derive(bevy::ecs::system::SystemParam)]
struct Stock<'w> {
    prefs: Option<Res<'w, Preferences>>,
    values: Res<'w, Balancing>,
    ledger: Res<'w, Ledger>,
    inventory: Res<'w, Inventory>,
    jetpacks: Res<'w, Jetpacks>,
    players: Res<'w, Players>,
    local: Res<'w, LocalPlayer>,
    fleet: Res<'w, Fleet>,
    robots: Res<'w, Robots>,
    helpers: Res<'w, Helpers>,
    buildings: Res<'w, Buildings>,
    ice: Option<Res<'w, crate::planet::ice::IceWorld>>,
    sandbox: Option<Res<'w, crate::game::sandbox::SandboxReplica>>,
    epoch: Option<Res<'w, SnapshotEpoch>>,
}

/// Actual E100 incident game-heat rate from frozen host values; unlike
/// nominal square meters this is meaningful in a volume world, still not
/// a promise of removal speed at a particular material.
fn volume_tool_rate(
    values: &Balancing,
    profile: &crate::balancing::strata::WorldProfile,
    key: &str,
) -> Option<f64> {
    use crate::tools::thermal::{self, MICRO_HEAT_PER_UNIT, ToolEmission};
    let micro_per_s = match thermal::tool_emission(values, profile, key).ok()? {
        ToolEmission::Continuous(rate) => rate.energy_uj_per_s as f64,
        ToolEmission::Pulse { hit, interval_s }
        | ToolEmission::Projectile {
            hit, interval_s, ..
        } => hit.energy_uj as f64 / interval_s,
    };
    Some(micro_per_s / MICRO_HEAT_PER_UNIT as f64)
}
fn heat_number(rate: f64) -> String {
    if rate > 0.0 && rate < 0.01 {
        format!("{rate:.6}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    } else {
        number(rate)
    }
}

impl Stock<'_> {
    fn language(&self) -> LocalLanguage {
        locale::active(self.prefs.as_deref())
    }

    /// The actual Ledger policy is minted only by the validated E162
    /// session. This is not a local preference or altered catalogue rule.
    fn sandbox_charge(&self)->bool { self.ledger.sandbox_unlimited() }
    fn sandbox_vehicle_denial(&self,click:&Click)->Option<&'static str>{
        if self.sandbox_charge() && self.local.0==PlayerId::GUEST
            && matches!(click,Click::Buy(item) if item.category==Category::Fahrzeug)
            && !self.sandbox.as_deref().and_then(|r|r.0.as_ref())
                .is_some_and(|s|s.guest.allows(crate::game::sandbox::Permission::Vehicle)) {
            Some(self.language().text("Host hat Fahrzeugkäufe noch nicht freigegeben.","Host has not permitted vehicle purchases."))
        }else{None}
    }
    fn quote_copy(&self,entry:&Entry,pending:bool)->String{
        quote_text_localized(self.language(),self.quote(&entry.click),entry,pending,self.sandbox_charge())
    }
    fn caption(&self,entry:&Entry)->String{
        let caption=action_caption(self.language(),entry);
        if self.sandbox_charge()&&self.quote(&entry.click).is_some(){
            let caption=caption.trim_end_matches("  >");
            return localized!(self.language(),"{caption} · Sandbox 0,00  >","{caption} · Sandbox 0.00  >")
        }
        caption
    }
    /// Gleiche Geldprüfung wie die tatsächliche Host-Buchung.
    fn unaffordable(&self, price: f64) -> Option<&'static str> {
        let lang = self.language();

        match self.ledger.affordability(price) {
            Ok(()) => None,
            Err(BuyError::InvalidPrice) => Some(lang.text("Ungültiger Preis.", "Invalid price.")),
            Err(_) => Some(lang.text("Dafür reicht das Geld nicht.", "Not enough funds.")),
        }
    }

    fn quote(&self, click: &Click) -> Option<Quote> {
        let (price, per_meter) = match click {
            Click::Buy(item)
                if item.category == Category::Ausruestung
                    && crate::ui::ice_scanner::key_level(&item.key).is_some() =>
            {
                if self.inventory.tools.contains(&item.key) {
                    return None;
                }
                (
                    crate::ui::ice_scanner::price(self.ice.as_ref()?.volume()?, &item.key)?,
                    false,
                )
            }
            Click::Buy(item)
                if item.category == Category::Ausruestung && self.jetpacks.unlocked =>
            {
                return None;
            }
            Click::Buy(item) => (catalog::price(&self.values, item)?, false),
            Click::Upgrade(id, path) => {
                let v = self.fleet.all.get(id)?;
                let level = match path {
                    UpgradePath::Breite => v.breite_stufe,
                    UpgradePath::Tempo => v.tempo_stufe,
                };
                (
                    catalog::upgrade_price(&self.values, v.kind.key(), *path, level)?,
                    false,
                )
            }
            Click::Build(mode) => {
                let v = &self.values.versorgung;
                match mode {
                    BuildMode::Gasanschluss => (v.gasanschluss_preis, false),
                    BuildMode::Pipeline => (v.pipeline_preis_pro_m, true),
                    BuildMode::Speicher => (v.speicher_preis, false),
                    BuildMode::Solarzelle => (v.solarzelle_preis, false),
                    _ => return None,
                }
            }
            _ => return None,
        };
        // An invalid, nonfinite wallet or price has no meaningful numerical
        // quote. The blocked button still gives the real Host comparison.
        if !price.is_finite()
            || price < 0.0
            || !self.ledger.money.is_finite()
            || self.ledger.money < 0.0
        {
            return None;
        }
        let mut quote = Quote::new(
            price,
            self.ledger.money,
            self.values.wirtschaft.geld_pro_m2,
            per_meter,
        );
        // A tiny positive numerical shortfall inside the genuine Host
        // tolerance is covered, not a second UI-specific money requirement.
        // The real balance/price are untouched; only the quote is normalized.
        if self.ledger.affordability(price).is_ok() {
            quote.missing = 0.0;
            quote.area_m2 = quote.area_m2.map(|_| 0.0);
        }
        // No single area tariff exists in a volume world. A current material
        // estimate belongs to the actual scanner reading, not a catalog
        // prediction based on legacy m².
        if self.ice.as_ref().is_some_and(|ice| ice.volume().is_some()) {
            quote.area_m2 = None;
        }
        Some(quote)
    }
    fn preview(&self, row: &Row) -> Option<CatalogPreview> {
        let key = match &row.entries.first()?.click {
            Click::Buy(item) => item.key.as_str(),
            Click::Equip(key) => key.as_str(),
            Click::Upgrade(id, _) | Click::Driver(id, _) => self.fleet.all.get(id)?.kind.key(),
            Click::Robot(id, _) => self.robots.all.get(id)?.key.as_str(),
            Click::Build(mode) => match mode {
                BuildMode::Gasanschluss => "gasanschluss",
                BuildMode::Pipeline => "pipeline",
                BuildMode::Speicher => "speicher",
                BuildMode::Solarzelle => "solarzelle",
                _ => return None,
            },
        };
        catalog_preview(key, &self.values)
    }
    fn rows(&self, tab: Tab) -> Vec<Row> {
        match tab {
            Tab::Werkzeuge => self.tools(),
            Tab::Ausruestung => self.equipment(),
            Tab::Fahrzeuge => self.vehicles(),
            Tab::Versorgung => self.supply(),
            Tab::Automatisierung => self.automation(),
        }
    }

    fn count(&self, click: &Click) -> Option<usize> {
        match click {
            Click::Buy(item) => Some(match item.category {
                Category::Werkzeug => usize::from(self.inventory.tools.contains(&item.key)),
                Category::Fahrzeug => self
                    .fleet
                    .all
                    .values()
                    .filter(|v| v.kind.key() == item.key)
                    .count(),
                Category::Roboter => self
                    .robots
                    .all
                    .values()
                    .filter(|v| v.key == item.key)
                    .count(),
                Category::Helfer => self.helpers.owned as usize,
                Category::Ausruestung => usize::from(
                    (item.key == jetpack::KEY && self.jetpacks.unlocked)
                        || self.inventory.tools.contains(&item.key),
                ),
            }),
            Click::Upgrade(id, path) => self.fleet.all.get(id).map(|v| match path {
                UpgradePath::Breite => v.breite_stufe as usize,
                UpgradePath::Tempo => v.tempo_stufe as usize,
            }),
            _ => None,
        }
    }

    fn tools(&self) -> Vec<Row> {
        let lang = self.language();
        let money = |v| locale::numeric_de(lang, money(v));
        let number = |v| locale::numeric_de(lang, number(v));
        let heat_number = |v| locale::numeric_de(lang, heat_number(v));
        let equipped = self
            .players
            .get(self.local.0)
            .map_or("", |p| p.tool.as_str());
        let mut rows = vec![Row::heading(lang.text(
            "Einmal kaufen, beide dürfen es benutzen. Wechseln mit Mausrad oder 1–9.",
            "Buy once, both players can use it. Switch with mouse wheel or 1–9.",
        ))];
        for item in catalog::items(&self.values, Category::Werkzeug) {
            let Some(settings) = self.values.werkzeuge.get(&item.key) else {
                continue;
            };
            let owned = self.inventory.tools.contains(&item.key);
            let entry = if owned {
                let active = item.key == equipped;
                Entry {
                    label: if active {
                        lang.text("Ausgerüstet", "Equipped")
                    } else {
                        lang.text("Ausrüsten", "Equip")
                    }
                    .into(),
                    blocked: active
                        .then_some(lang.text("Das hältst du schon in der Hand.", "Already held.")),
                    click: Click::Equip(item.key.clone()),
                }
            } else {
                let Some(price) = catalog::price(&self.values, &item) else {
                    continue;
                };
                Entry {
                    label: localized!(lang, "Kaufen · {}", "Buy · {}", money(price)),
                    blocked: self.unaffordable(price),
                    click: Click::Buy(item.clone()),
                }
            };
            let comparison = if let Some(volume) = self.ice.as_ref().and_then(|ice| ice.volume()) {
                let offer = volume_tool_rate(&self.values, &volume.profile, &item.key);
                let current = volume_tool_rate(&self.values, &volume.profile, equipped);
                match (offer, current) {
                    (Some(rate), Some(old)) if old > 0.0 => localized!(
                        lang,
                        "{} → {} SWE/s Wärmeangebot ({}×)",
                        "{} → {} SWE/s heat supply ({}×)",
                        heat_number(old),
                        heat_number(rate),
                        locale::decimal(lang, rate / old, 1)
                    ),
                    (Some(rate), _) => localized!(
                        lang,
                        "{} SWE/s Wärmeangebot",
                        "{} SWE/s heat supply",
                        heat_number(rate)
                    ),
                    _ => lang
                        .text("Wärmeangebot nicht verfügbar", "Heat supply unavailable")
                        .into(),
                }
            } else {
                let current_rate = self
                    .values
                    .werkzeuge
                    .get(equipped)
                    .map_or(0.0, |tool| tool_rate(&self.values, tool));
                let rate = tool_rate(&self.values, settings);
                if current_rate > 0.0 {
                    localized!(
                        lang,
                        "{} → {} m²/s Nennleistung ({}×)",
                        "{} → {} m²/s rated output ({}×)",
                        number(current_rate),
                        number(rate),
                        locale::decimal(lang, rate / current_rate, 1)
                    )
                } else {
                    localized!(
                        lang,
                        "{} m²/s Nennleistung",
                        "{} m²/s rated output",
                        number(rate)
                    )
                }
            };
            rows.push(Row {
                title: locale::equipment(lang, &item.key),
                detail: localized!(
                    lang,
                    "{comparison} · Reichweite {} m · {}",
                    "{comparison} · Reach {} m · {}",
                    number(settings.reichweite_m),
                    if owned {
                        lang.text("freigeschaltet", "unlocked")
                    } else {
                        lang.text("einmalige Freischaltung", "one-time unlock")
                    }
                ),
                entries: vec![entry],
            });
        }
        rows
    }

    fn equipment(&self) -> Vec<Row> {
        let lang = self.language();
        let money = |v| locale::numeric_de(lang, money(v));
        let number = |v| locale::numeric_de(lang, number(v));

        let mut rows = vec![Row::heading(lang.text(
            "Einmalige Teamausrüstung · kein auswählbares Handwerkzeug",
            "One-time team equipment · not a selectable hand tool",
        ))];
        let jetpack = &self.values.jetpack;
        rows.push(Row {
            title: lang.text("Jetpack · Teamausrüstung","Jetpack · Team equipment").into(),
            detail: localized!(lang,"{} → {} s Schubreserve je Spieler · Lufttempo bis {} m/s · keine Auftauwirkung · am Boden aufladen","{} → {} s thrust reserve per player · airspeed up to {} m/s · no thawing · recharge on ground",
                if self.jetpacks.unlocked {number(jetpack.reserve_s)} else {"0".into()}, number(jetpack.reserve_s),number(jetpack.lufttempo_m_pro_s),
            ),
            entries: vec![Entry {
                label: if self.jetpacks.unlocked { lang.text("Team freigeschaltet","Unlocked for team").into() } else { localized!(lang,"Kaufen · {}","Buy · {}", money(jetpack.preis)) },
                blocked: if self.jetpacks.unlocked { Some(lang.text("Bereits für beide freigeschaltet.","Already unlocked for both players.")) }
                    else if !jetpack::can_unlock(&self.inventory) { Some(lang.text("Erst ein anderes Werkzeug als Atem freischalten.","Unlock a tool other than Breath first.")) }
                    else { self.unaffordable(jetpack.preis) },
                click: Click::Buy(ItemKey {category:Category::Ausruestung,key:jetpack::KEY.into()}),
            }],
        });
        if let Some(volume) = self.ice.as_ref().and_then(|ice| ice.volume()) {
            use crate::ui::ice_scanner as scan;
            let current = scan::level(&self.inventory);
            for (i, key) in scan::KEYS.iter().enumerate() {
                let n = i + 2;
                let price = scan::price(volume, key).unwrap();
                rows.push(Row {
                    title: locale::equipment(lang, key),
                    detail: match n {
                        2 => lang.text("Resttiefe am Ziel", "Remaining depth at target"),
                        3 => lang.text("Verbleibendes Schichtprofil", "Remaining layer profile"),
                        4 => lang.text("Adern im lokalen Scan", "Veins in local scan"),
                        _ => lang.text("Globale Vorkommenskarte", "Global deposit map"),
                    }
                    .into(),
                    entries: vec![Entry {
                        label: if n <= current {
                            lang.text("Team freigeschaltet", "Unlocked for team").into()
                        } else {
                            localized!(lang, "Kaufen - {}", "Buy - {}", money(price))
                        },
                        blocked: if n <= current {
                            Some(lang.text("Bereits freigeschaltet.", "Already unlocked."))
                        } else if n != current + 1 {
                            Some(
                                lang.text(
                                    "Vorherige Stufe erforderlich.",
                                    "Previous level required.",
                                ),
                            )
                        } else {
                            self.unaffordable(price)
                        },
                        click: Click::Buy(ItemKey {
                            category: Category::Ausruestung,
                            key: (*key).into(),
                        }),
                    }],
                });
            }
        }
        rows
    }

    /// Mehrfach kaufbarer Artikel.
    fn repeatable(&self, item: ItemKey, stats: String, owned: usize) -> Option<Row> {
        let lang = self.language();
        let money = |v| locale::numeric_de(lang, money(v));

        let price = catalog::price(&self.values, &item)?;
        let click=Click::Buy(item.clone());
        Some(Row {
            title: locale::equipment(lang, &item.key),
            detail: localized!(
                lang,
                "{stats} · mehrfach kaufbar · vorhanden: {owned}",
                "{stats} · repeatable purchase · owned: {owned}"
            ),
            entries: vec![Entry {
                label: localized!(lang, "Kaufen · {}", "Buy · {}", money(price)),
                blocked: self.sandbox_vehicle_denial(&click).or_else(||self.unaffordable(price)),
                click,
            }],
        })
    }

    fn vehicles(&self) -> Vec<Row> {
        let lang = self.language();

        let number = |v| locale::numeric_de(lang, number(v));

        let mut rows = vec![Row::heading(lang.text(
            "Neue Fahrzeuge stehen gleich vor dir.",
            "New vehicles appear in front of you.",
        ))];
        for item in catalog::items(&self.values, Category::Fahrzeug) {
            let Some(s) = self.values.fahrzeuge.get(&item.key) else {
                continue;
            };
            let mut stats = drive_stats_localized(lang, s.breite_m[0], s.tempo_m_pro_s[0]);
            if s.breite_m[0] > 0. {
                stats += &localized!(
                    lang,
                    " · +{} m²/s pro eingesetztem Fahrzeug",
                    " · +{} m²/s per active vehicle",
                    number(s.breite_m[0] * s.tempo_m_pro_s[0])
                );
            } else {
                stats += &localized!(
                    lang,
                    " · zu Fuß {} → {} m/s",
                    " · on foot {} → {} m/s",
                    number(self.values.bewegung.sprinttempo_m_pro_s),
                    number(s.tempo_m_pro_s[0])
                );
            }
            if let Some(liters) = s.tank_l {
                stats += &localized!(lang, " · Tank {} l", " · Fuel {} l", number(liters));
            }
            if let Some(kwh) = s.akku_kwh {
                stats += &localized!(lang, " · Akku {} kWh", " · Battery {} kWh", number(kwh));
            }
            if let Some(speed) = s.flugtempo_m_pro_s {
                stats += &localized!(lang, " · Flug {} m/s", " · Flight {} m/s", number(speed));
            }
            let owned = self
                .fleet
                .all
                .values()
                .filter(|v| v.kind.key() == item.key)
                .count();
            rows.extend(self.repeatable(item, stats, owned));
        }
        if !self.fleet.all.is_empty() {
            rows.push(Row::heading(lang.text(
                "Eure Flotte · jede Ausbaustufe einmalig",
                "Your fleet · each upgrade level is unique",
            )));
        }
        for vehicle in self.fleet.all.values() {
            rows.push(Row {
                title: vehicle_name_localized(lang, vehicle),
                detail: format!(
                    "{} · {}",
                    drive_stats_localized(
                        lang,
                        vehicle.width_m(&self.values),
                        vehicle.max_speed(&self.values)
                    ),
                    driver_text_localized(lang, vehicle)
                ),
                entries: vec![
                    self.upgrade(
                        vehicle,
                        UpgradePath::Breite,
                        lang.text("Breite", "Width"),
                        vehicle.breite_stufe,
                    ),
                    self.upgrade(
                        vehicle,
                        UpgradePath::Tempo,
                        lang.text("Tempo", "Speed"),
                        vehicle.tempo_stufe,
                    ),
                ],
            });
        }
        rows
    }

    fn upgrade(&self, vehicle: &Vehicle, path: UpgradePath, name: &str, level: u8) -> Entry {
        let lang = self.language();
        let money = |v| locale::numeric_de(lang, money(v));
        let number = |v| locale::numeric_de(lang, number(v));

        let price = catalog::upgrade_price(&self.values, vehicle.kind.key(), path, level);
        let (text, blocked) = match price {
            Some(price) => (money(price), self.unaffordable(price)),
            None if level >= 3 => (
                lang.text("voll", "max").into(),
                Some(lang.text("Schon voll ausgebaut.", "Fully upgraded.")),
            ),
            None => (
                lang.text("gesperrt", "locked").into(),
                Some(lang.text(
                    "Bringt diesem Fahrzeug nichts.",
                    "Does not benefit this vehicle.",
                )),
            ),
        };
        let s = vehicle.settings(&self.values);
        let levels = match path {
            UpgradePath::Breite => s.breite_m,
            UpgradePath::Tempo => s.tempo_m_pro_s,
        };
        let unit = match path {
            UpgradePath::Breite => "m",
            UpgradePath::Tempo => "m/s",
        };
        let comparison = if level < 3 && price.is_some() {
            format!(
                "{} → {} {unit}",
                number(levels[level as usize]),
                number(levels[level as usize + 1])
            )
        } else {
            format!("{} {unit}", number(levels[level.min(3) as usize]))
        };
        let gain = if price.is_some() && level < 3 && vehicle.width_m(&self.values) > 0. {
            let before = vehicle.width_m(&self.values) * vehicle.max_speed(&self.values);
            let after = match path {
                UpgradePath::Breite => levels[level as usize + 1] * vehicle.max_speed(&self.values),
                UpgradePath::Tempo => vehicle.width_m(&self.values) * levels[level as usize + 1],
            };
            format!(" (+{} m²/s)", number(after - before))
        } else {
            String::new()
        };
        Entry {
            label: format!("{name} {comparison}{gain} · {text}"),
            click: Click::Upgrade(vehicle.id, path),
            blocked,
        }
    }

    fn supply(&self) -> Vec<Row> {
        let lang = self.language();
        let money = |v| locale::numeric_de(lang, money(v));
        let number = |v| locale::numeric_de(lang, number(v));

        let s = &self.values.versorgung;
        let count = |matches: fn(&BuildKind) -> bool| {
            self.buildings
                .all
                .values()
                .filter(|b| matches(&b.kind))
                .count()
        };
        let row = |title: &str, stats: String, price: f64, unit: &str, mode, owned: usize| Row {
            title: title.into(),
            detail: localized!(
                lang,
                "{stats} · mehrfach kaufbar · vorhanden: {owned}",
                "{stats} · repeatable purchase · owned: {owned}"
            ),
            entries: vec![Entry {
                label: localized!(lang, "Bauen · {}{unit}", "Build · {}{unit}", money(price)),
                blocked: self.unaffordable(price),
                click: Click::Build(mode),
            }],
        };
        vec![
            Row::heading(lang.text(
                "Bezahlt wird beim Bestätigen des Bauorts (G), Abbrechen mit X.",
                "Pay when confirming placement (G), cancel with X.",
            )),
            row(
                lang.text("Gasanschluss", "Gas connection"),
                localized!(
                    lang,
                    "{} l/s · auf ein freies Gasfeld",
                    "{} l/s · place on free gas field",
                    number(s.gas_l_pro_s)
                ),
                s.gasanschluss_preis,
                "",
                BuildMode::Gasanschluss,
                count(|k| matches!(k, BuildKind::Gasanschluss { .. })),
            ),
            row(
                lang.text("Pipeline", "Pipeline"),
                lang.text("Verlängert einen Gasanschluss", "Extends a gas connection")
                    .into(),
                s.pipeline_preis_pro_m,
                lang.text(" pro m", " per m"),
                BuildMode::Pipeline,
                count(|k| matches!(k, BuildKind::Pipeline { .. })),
            ),
            row(
                lang.text("Speicher", "Battery bank"),
                localized!(
                    lang,
                    "{} kWh · lädt mit {} kW",
                    "{} kWh · charges at {} kW",
                    number(s.speicher_kwh),
                    number(s.ladeleistung_kw)
                ),
                s.speicher_preis,
                "",
                BuildMode::Speicher,
                count(|k| matches!(k, BuildKind::Speicher)),
            ),
            row(
                lang.text("Solarzelle", "Solar panel"),
                localized!(
                    lang,
                    "{} kW · höchstens {} m vom Speicher",
                    "{} kW · max {} m from battery",
                    number(s.solarzelle_kw),
                    number(s.kabel_max_m)
                ),
                s.solarzelle_preis,
                "",
                BuildMode::Solarzelle,
                count(|k| matches!(k, BuildKind::Solarzelle { .. })),
            ),
        ]
    }

    fn automation(&self) -> Vec<Row> {
        let lang = self.language();

        let auto = &self.values.automatisierung;
        let mut rows = vec![Row::heading(
            lang.text("Roboter: Der Host sucht einen freien, tragfähigen Platz in Reichweite. Ohne Platz kein Kauf. Zuweisen gilt für das Feld unter deinen Füßen.","Robots: The host finds a clear, stable spot within reach. No spot, no purchase. Assignment applies to the field beneath you."),
        )];
        for item in catalog::items(&self.values, Category::Roboter) {
            let s = match item.key.as_str() {
                "kleiner_roboter" => &auto.kleiner_roboter,
                "grosser_roboter" => &auto.grosser_roboter,
                _ => continue,
            };
            let owned = self
                .robots
                .all
                .values()
                .filter(|r| r.key == item.key)
                .count();
            rows.extend(self.repeatable(
                item,
                drive_stats_localized(lang, s.breite_m, s.tempo_m_pro_s),
                owned,
            ));
        }
        let free = (self.helpers.owned as usize).saturating_sub(self.helpers.assigned.len());
        for item in catalog::items(&self.values, Category::Helfer) {
            rows.extend(self.repeatable(
                item,
                localized!(
                    lang,
                    "Fährt Arbeitsfahrzeuge ab Unimog · frei: {free}",
                    "Operates work vehicles from Unimog onward · free: {free}"
                ),
                self.helpers.owned as usize,
            ));
        }

        let assignment = |hex: Option<HexId>, assign: Click, recall: Click, blocked| {
            vec![
                Entry {
                    label: lang.text("Auf dieses Feld", "Assign to this field").into(),
                    click: assign,
                    blocked,
                },
                Entry {
                    label: lang.text("Abberufen", "Recall").into(),
                    click: recall,
                    blocked: hex.is_none().then_some(
                        lang.text("Hat gerade keinen Auftrag.", "No current assignment."),
                    ),
                },
            ]
        };
        let field = |hex: Option<HexId>| match hex {
            Some(hex) => localized!(lang, "Feld {}", "Field {}", hex.0),
            None => lang.text("ohne Auftrag", "unassigned").into(),
        };
        if !self.robots.all.is_empty() {
            rows.push(Row::heading(lang.text("Eure Roboter", "Your robots")));
        }
        for robot in self.robots.all.values() {
            rows.push(Row {
                title: format!("{} {}", locale::equipment(lang, &robot.key), robot.id.0),
                detail: format!(
                    "{}{}",
                    field(robot.hex),
                    if robot.working {
                        lang.text(" · arbeitet", " · working")
                    } else {
                        ""
                    }
                ),
                entries: assignment(
                    robot.hex,
                    Click::Robot(robot.id, true),
                    Click::Robot(robot.id, false),
                    None,
                ),
            });
        }
        let mut workers = self
            .fleet
            .all
            .values()
            .filter(|v| v.kind.is_worker())
            .peekable();
        if workers.peek().is_some() {
            rows.push(Row::heading(lang.text(
                "Helfer auf euren Fahrzeugen",
                "Operators on your vehicles",
            )));
        }
        for vehicle in workers {
            let hex = self.helpers.assigned.get(&vehicle.id).copied();
            let blocked = if matches!(vehicle.driver, Some(Driver::Player(_))) {
                Some(lang.text(
                    "Da sitzt schon jemand am Steuer.",
                    "Someone is already driving.",
                ))
            } else if hex.is_none() && free == 0 {
                Some(lang.text("Kein freier Helfer.", "No free operator."))
            } else {
                None
            };
            rows.push(Row {
                title: vehicle_name_localized(lang, vehicle),
                detail: format!("{} · {}", field(hex), driver_text_localized(lang, vehicle)),
                entries: assignment(
                    hex,
                    Click::Driver(vehicle.id, true),
                    Click::Driver(vehicle.id, false),
                    blocked,
                ),
            });
        }
        rows
    }
}

fn vehicle_name_localized(lang: LocalLanguage, vehicle: &Vehicle) -> String {
    format!(
        "{} {}",
        locale::equipment(lang, vehicle.kind.key()),
        vehicle.id.0
    )
}

fn driver_text_localized(lang: LocalLanguage, vehicle: &Vehicle) -> String {
    match vehicle.driver {
        Some(Driver::Player(id)) => {
            localized!(lang, "Spieler {} fährt", "Player {} driving", id.0 + 1)
        }
        Some(Driver::Helper) => lang.text("Helfer fährt", "Operator driving").into(),
        None => lang.text("steht frei", "available").into(),
    }
}

/// Leistung auf frischem Eis.
fn tool_rate(values: &Balancing, tool: &ToolSettings) -> f64 {
    let shots = || {
        let projectile = values.projektile.get(tool.projektil.as_ref()?)?;
        Some(projectile.flaeche_m2 / tool.intervall_s.filter(|s| *s > 0.0)?)
    };
    tool.m2_pro_s.or_else(shots).unwrap_or(0.0)
}

fn drive_stats_localized(lang: LocalLanguage, width_m: f64, speed: f64) -> String {
    let number = |v| locale::numeric_de(lang, number(v));
    if width_m > 0.0 {
        localized!(
            lang,
            "{} m²/s · {} m breit · {} m/s",
            "{} m²/s · {} m wide · {} m/s",
            number(width_m * speed),
            number(width_m),
            number(speed)
        )
    } else {
        localized!(
            lang,
            "Transport, taut nicht auf · {} m/s",
            "Transport, does not thaw · {} m/s",
            number(speed)
        )
    }
}

/// Deutsche Schreibweise mit bis zu zwei Nachkommastellen.
fn number(value: f64) -> String {
    let text = money(value);
    match text.split_once(',') {
        Some((whole, "00")) => whole.into(),
        Some((whole, rest)) => format!("{whole},{}", rest.trim_end_matches('0')),
        None => text,
    }
}

/// Vorläufig, bis E07 eine gemeinsame Geldanzeige liefert.
fn money(value: f64) -> String {
    let cents = (value.abs() * 100.0).round() as u64;
    let digits = (cents / 100).to_string();
    let mut whole = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            whole.push('.');
        }
        whole.push(digit);
    }
    let sign = if value < 0.0 && cents > 0 { "-" } else { "" };
    format!("{sign}{whole},{:02}", cents % 100)
}

// ---------------------------------------------------------------- Fenster

const REFRESH_S: f32 = 0.1;
const SHADE: Color = Color::srgba(0.013, 0.035, 0.055, 0.36);

// E191 local fieldbook presentation. These are the already activated
// original Doti materials; no new asset family, theme or transaction.
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const SECONDARY_INK: Color = Color::srgb_u8(54, 85, 81);
const RUST: Color = Color::srgb_u8(131, 57, 38);
const OCHRE: Color = Color::srgb_u8(110, 69, 34);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const DISABLED_PAPER: Color = Color::srgb_u8(224, 222, 203);
const DISABLED_INK: Color = Color::srgb_u8(83, 91, 82);
const EQUIPMENT_PX: f32 = 72.;
const MODEL_WIDTH_PX: f32 = 156.;
const MODEL_HEIGHT_PX: f32 = MODEL_WIDTH_PX * 188. / 260.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum ShopPicture {
    Book,
    Primary,
    Rest,
    Hot,
    Down,
    Disabled,
    Focus,
}
const SHOP_ART_PATHS: [&str; 7] = [
    "studio/cozy/menus/fieldbook.png",
    "studio/cozy/menus/button-primary.png",
    "studio/cozy/menus/button-rest.png",
    "studio/cozy/menus/button-hot.png",
    "studio/cozy/menus/button-down.png",
    "studio/cozy/menus/button-disabled.png",
    "studio/cozy/menus/focus-ring.png",
];
#[derive(Resource, Default)]
struct ShopArt([Handle<Image>; SHOP_ART_PATHS.len()]);
impl ShopArt {
    fn handle(&self, picture: ShopPicture) -> Handle<Image> {
        self.0[picture as usize].clone()
    }
    fn ready(&self, server: Option<&AssetServer>, picture: ShopPicture) -> bool {
        server.is_some_and(|s| s.is_loaded_with_dependencies(self.0[picture as usize].id()))
    }
    fn image(&self, picture: ShopPicture) -> ImageNode {
        let border = if picture == ShopPicture::Book {
            // Same expanded paper approach as the real Core settings:
            // protect the binding and edge illustrations in the corner
            // slices, rather than stretching the whole portrait texture.
            BorderRect {
                min_inset: Vec2::new(95., 82.),
                max_inset: Vec2::new(170., 100.),
            }
        } else {
            BorderRect::axes(19., 12.)
        };
        ImageNode::new(self.handle(picture))
            .with_mode(NodeImageMode::Sliced(TextureSlicer {
                border,
                ..default()
            }))
            .with_visual_box(VisualBox::BorderBox)
    }
}
fn load_shop_art(server: Option<Res<AssetServer>>, mut art: ResMut<ShopArt>) {
    if let Some(server) = server {
        for (handle, path) in art.0.iter_mut().zip(SHOP_ART_PATHS) {
            *handle = server.load(path);
        }
    }
}
#[derive(Component)]
struct ShopBook;
#[derive(Component)]
struct ShopFocusRing(Entity);

fn shop_picture(style: ButtonStyle, hover: bool, press: bool, disabled: bool) -> ShopPicture {
    if disabled {
        ShopPicture::Disabled
    } else if press {
        ShopPicture::Down
    } else if hover {
        ShopPicture::Hot
    } else if matches!(style, ButtonStyle::Primary | ButtonStyle::Selected) {
        ShopPicture::Primary
    } else {
        ShopPicture::Rest
    }
}
fn fallback_button_fill(picture: ShopPicture) -> Color {
    match picture {
        ShopPicture::Primary => APRICOT,
        ShopPicture::Hot => Color::srgb_u8(186, 223, 204),
        ShopPicture::Down => Color::srgb_u8(234, 165, 106),
        ShopPicture::Disabled => DISABLED_PAPER,
        _ => MINT,
    }
}
fn notice_colors(kind: ShopNotice) -> (Color, Color) {
    // Unknown/pending are not a host rejection or success. Preserve
    // their distinct actual receipt state and verbatim text.
    match kind {
        ShopNotice::Error => (RUST, Color::srgb_u8(254, 226, 203)),
        ShopNotice::Pending | ShopNotice::Unknown => (OCHRE, Color::srgb_u8(249, 222, 170)),
        ShopNotice::Confirmed => (SECONDARY_INK, MINT),
        ShopNotice::Info => (INK, Color::srgb_u8(246, 232, 197)),
    }
}
fn quote_ink(entry: &Entry, pending: bool) -> Color {
    if entry.blocked.is_some() {
        RUST
    } else if pending && is_trade(&entry.click) {
        OCHRE
    } else {
        INK
    }
}

fn text_bundle(text: impl Into<String>, role: TypeRole) -> impl Bundle {
    let size = match role {
        TypeRole::Display => 36.,
        TypeRole::Heading => 24.,
        TypeRole::Body => 18.,
        TypeRole::Caption => 16.,
        TypeRole::Metric => 18.,
        TypeRole::Overline => 15.,
    };
    (
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(if role == TypeRole::Overline {
            SECONDARY_INK
        } else {
            INK
        }),
        role,
        Pickable::IGNORE,
    )
}

fn register_shop_paint(app: &mut App) {
    // Keep StyledButton on the REAL native button: the existing theme
    // handles press/reduced-motion, and E148 IconMotion uses it as anchor.
    // The global painter runs before UiSystems::Prepare. Resolve only the
    // shop's image/ink after actual focus updates, using the proven Core
    // order (no inverse Prepare constraint -> no PostLayout schedule cycle).
    app.add_systems(
        PostUpdate,
        (paint_shop_book, paint_shop_buttons, paint_shop_focus)
            .chain()
            .after(bevy::input_focus::InputFocusSystems::FocusChangeEvents)
            .run_if(in_state(GameState::Playing)),
    );
}
fn paint_shop_book(
    art: Res<ShopArt>,
    server: Option<Res<AssetServer>>,
    mut books: Query<&mut BackgroundColor, With<ShopBook>>,
) {
    let fill = if art.ready(server.as_deref(), ShopPicture::Book) {
        Color::NONE
    } else {
        PAPER
    };
    for mut background in &mut books {
        background.set_if_neq(BackgroundColor(fill));
    }
}
fn paint_shop_buttons(
    art: Res<ShopArt>,
    server: Option<Res<AssetServer>>,
    focus: Option<Res<InputFocus>>,
    mut buttons: Query<
        (
            Entity,
            &StyledButton,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut ImageNode,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Outline,
            &Children,
        ),
        With<ShopButton>,
    >,
    mut captions: Query<&mut TextColor, With<ButtonCaption>>,
) {
    let focus = focus.and_then(|f| f.get());
    let ring_ready = art.ready(server.as_deref(), ShopPicture::Focus);
    for (
        entity,
        style,
        hover,
        pressed,
        disabled,
        mut image,
        mut fill,
        mut border,
        mut outline,
        children,
    ) in &mut buttons
    {
        let picture = shop_picture(style.0, hover.get(), pressed, disabled);
        let ready = art.ready(server.as_deref(), picture);
        let handle = art.handle(picture);
        if image.image != handle {
            image.image = handle;
        }
        fill.set_if_neq(BackgroundColor(if ready {
            Color::NONE
        } else {
            fallback_button_fill(picture)
        }));
        border.set_if_neq(BorderColor::all(if ready {
            Color::NONE
        } else {
            SECONDARY_INK
        }));
        outline.set_if_neq(Outline::new(
            px(2.),
            px(1.),
            if focus == Some(entity) && !ring_ready {
                INK
            } else {
                Color::NONE
            },
        ));
        let ink = if disabled { DISABLED_INK } else { INK };
        for child in children.iter() {
            if let Ok(mut color) = captions.get_mut(child) {
                color.set_if_neq(TextColor(ink));
            }
        }
    }
}
fn paint_shop_focus(
    art: Res<ShopArt>,
    server: Option<Res<AssetServer>>,
    focus: Option<Res<InputFocus>>,
    mut rings: Query<(&ShopFocusRing, &mut Visibility)>,
) {
    let focus = focus.and_then(|f| f.get());
    let ready = art.ready(server.as_deref(), ShopPicture::Focus);
    for (ring, mut visibility) in &mut rings {
        visibility.set_if_neq(if ready && focus == Some(ring.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Stable identity survives a successful one-time tool purchase: the exact
/// same card becomes Equip rather than using a new entity or losing focus.
fn entry_key(click: &Click) -> String {
    match click {
        Click::Equip(key) => format!("shop:tool:{key}"),
        Click::Buy(item) if item.category == Category::Werkzeug => {
            format!("shop:tool:{}", item.key)
        }
        _ => format!("shop-entry:{click:?}"),
    }
}
fn action_caption(lang: LocalLanguage, entry: &Entry) -> String {
    match &entry.click {
        Click::Buy(_) if entry.label.starts_with(lang.text("Kaufen", "Buy")) => {
            lang.text("Kaufen  >", "Buy  >").into()
        }
        Click::Build(_) => lang.text("Bauort wählen  >", "Select placement  >").into(),
        Click::Upgrade(..) => entry
            .label
            .rsplit_once('·')
            .map_or_else(|| entry.label.clone(), |(text, _)| text.trim_end().into()),
        _ => entry.label.clone(),
    }
}
fn exact_money(value: f64) -> String {
    if value > 0. && value < 0.01 {
        format!("{value:.4}").replace('.', ",")
    } else {
        money(value)
    }
}
fn receipt_copy(lang:LocalLanguage,notice:&str,sandbox_zero:bool)->String{
    let text=locale::legacy_notice(lang,notice);
    if sandbox_zero {
        format!("{text} · {}",lang.text("Sandbox: Abbuchung 0,00","Sandbox: charged 0.00"))
    }else{text}
}
#[cfg(test)]
pub(crate) fn assert_e162_shop_copy(world:&mut World,expected_free:bool,guest_allowed:bool){
    use bevy::ecs::system::RunSystemOnce;
    world.init_resource::<Helpers>();
    world.init_resource::<Preferences>();
    for lang in [LocalLanguage::De,LocalLanguage::En]{
        world.resource_mut::<Preferences>().language=lang;
        let (price,nominal,missing,blocked,quote,caption)=world.run_system_once(|stock:Stock|{
            let item=ItemKey{category:Category::Fahrzeug,key:crate::vehicles::fleet::VehicleKind::GKlasse.key().into()};
            let row=stock.repeatable(item.clone(),"actual catalogue".into(),0).unwrap();
            let entry=&row.entries[0];
            let q=stock.quote(&entry.click).unwrap();
            (q.price,catalog::price(&stock.values,&item).unwrap(),q.missing,entry.blocked,
                stock.quote_copy(entry,false),stock.caption(entry))
        }).unwrap();
        assert_eq!(price,nominal);assert!(nominal>0.);
        if expected_free{
            assert_eq!(missing,0.);
            let zero=lang.text("0,00","0.00");
            assert!(quote.contains("Sandbox")&&quote.contains(zero)&&quote.contains(lang.text("Regulär","Regular")));
            assert!(caption.contains("Sandbox")&&caption.contains(zero));
            assert_eq!(blocked.is_none(),guest_allowed);
            if !guest_allowed {assert!(quote.contains(lang.text("freigegeben","permitted")));}
            assert!(receipt_copy(lang,"Bestätigt: Geländewagen",true).contains(lang.text("Abbuchung 0,00","charged 0.00")));
        }else{
            assert!(missing>0.&&blocked.is_some());
            assert!(!quote.contains("Sandbox")&&!caption.contains("Sandbox"));
            assert!(!receipt_copy(lang,"Bestätigt: Geländewagen",false).contains("Sandbox"));
        }
    }
}
fn quote_text(quote: Option<Quote>, entry: &Entry, pending: bool) -> String {
    quote_text_localized(LocalLanguage::De, quote, entry, pending,false)
}
fn quote_text_localized(
    lang: LocalLanguage,
    quote: Option<Quote>,
    entry: &Entry,
    pending: bool,
    sandbox: bool,
) -> String {
    let exact_money = |v| locale::numeric_de(lang, exact_money(v));
    let number = |v| locale::numeric_de(lang, number(v));
    let mut result = quote
        .map(|q| {
            if sandbox {
                let payable=if q.per_meter {
                    lang.text("Sandbox · zahlbar 0,00 gesamt","Sandbox · payable 0.00 total")
                }else{lang.text("Sandbox · zahlbar 0,00","Sandbox · payable 0.00")};
                let normal=if q.per_meter{
                    localized!(lang,"Regulär {} / m · Bauortprüfung bleibt","Regular {} / m · placement rules still apply",exact_money(q.price))
                }else{
                    localized!(lang,"Regulär {}","Regular {}",exact_money(q.price))
                };
                return format!("{payable}  |  {normal}")
            }
            let price = if q.per_meter {
                localized!(
                    lang,
                    "{} / m · Endpreis am Bauort",
                    "{} / m · Final price at placement",
                    exact_money(q.price)
                )
            } else {
                localized!(lang, "Preis {}", "Price {}", exact_money(q.price))
            };
            if q.missing > 0.0 {
                let missing = if q.missing < 0.0001 {
                    lang.text("Fehlen < 0,0001", "Missing < 0.0001").to_owned()
                } else {
                    localized!(lang, "Fehlen {}", "Missing {}", exact_money(q.missing))
                };
                let area = q
                    .area_m2
                    .map(|area| {
                        localized!(
                            lang,
                            " · {} m² frisches Eis",
                            " · {} m² fresh ice",
                            if area > 0. && area < 0.0001 {
                                lang.text("< 0,0001", "< 0.0001").to_owned()
                            } else if area > 0. && area < 0.01 {
                                exact_money(area)
                            } else {
                                number(area)
                            }
                        )
                    })
                    .unwrap_or_default();
                format!("{price}  |  {missing}{area}")
            } else {
                localized!(lang, "{price}  |  gedeckt", "{price}  |  covered")
            }
        })
        .unwrap_or_default();
    if let Some(reason) = entry.blocked {
        if !result.is_empty() {
            result.push_str("\n");
        }
        result.push_str(reason);
    } else if pending
        && matches!(
            entry.click,
            Click::Buy(..) | Click::Upgrade(..) | Click::Build(..)
        )
    {
        if !result.is_empty() {
            result.push_str("\n");
        }
        result.push_str(lang.text(
            "Vorigen Hostauftrag zuerst klären.",
            "Resolve previous host order first.",
        ));
    }
    result
}
#[derive(Component, Clone, Copy, Debug)]
enum ShopButton {
    Tab(Tab),
    Entry(usize, usize),
    RetryPurchase,
    DismissPurchase,
    Close,
}
struct RowView {
    row: Row,
    title: Entity,
    detail: Option<Entity>,
    labels: Vec<Entity>,
    quotes: Vec<Entity>,
    preview: Option<CatalogPreview>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ShopNotice {
    #[default]
    Info,
    Pending,
    Unknown,
    Error,
    Confirmed,
}
#[derive(Resource, Default)]
struct ShopUi {
    tab: Tab,
    visible_tab: Option<Tab>,
    panel: Option<Panel>,
    rows: Vec<RowView>,
    rebuild: bool,
    message: String,
    message_kind: ShopNotice,
    /// A zero-debit label belongs only to the exact confirmed receipt and
    /// snapshot epoch; neither stale tool unlocks nor later worlds inherit it.
    zero_debit_message: Option<(u64,String)>,
    unlock_notice: Option<String>,
    next_refresh: f32,
    pending: Option<PendingPurchase>,
    scroll_by_tab: BTreeMap<Tab, Vec2>,
    focus_by_tab: BTreeMap<Tab, String>,
}
const PURCHASE_TIMEOUT_S: f64 = 4.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PurchaseWait {
    Waiting,
    Unknown,
}
struct PendingPurchase {
    click: Click,
    token: LocalPurchaseToken,
    /// Existing receipt is only a stale floor if the new connection were
    /// to reuse an input number. It can never by itself confirm a trade.
    prior_receipt: Option<u32>,
    observed_seq: Option<u32>,
    title: String,
    since: f64,
    phase: PurchaseWait,
    scope_lost: bool,
    last_retry: Option<f64>,
    can_retry: bool,
}
enum PurchasePoll {
    Wait,
    Unknown(String),
    Receipt(PurchaseReceipt),
}
fn purchase_connected(role: Role, net: Option<&NetStatus>) -> bool {
    role != Role::Guest || matches!(net, Some(NetStatus::Connected))
}
impl PendingPurchase {
    fn enqueue(
        outbox: &mut Outbox,
        click: Click,
        kind: ActionKind,
        title: String,
        now: f64,
        epoch: u64,
        player: PlayerId,
        role: Role,
        feedback: &PurchaseFeedback,
    ) -> Option<Self> {
        let same = match (&click, &kind) {
            (Click::Buy(a), ActionKind::Buy { item: b, .. }) => a == b,
            (
                Click::Upgrade(a, p),
                ActionKind::Upgrade {
                    vehicle: b,
                    path: q,
                },
            ) => a == b && p == q,
            _ => false,
        };
        if !same {
            return None;
        }
        let token = outbox.push_purchase(kind, epoch, player, role)?;
        Some(Self {
            click,
            token,
            prior_receipt: feedback.0.get(&player).map(|r| r.seq),
            observed_seq: None,
            title,
            since: now,
            phase: PurchaseWait::Waiting,
            scope_lost: false,
            last_retry: None,
            can_retry: false,
        })
    }
    fn exact_receipt<'a>(
        &self,
        outbox: &Outbox,
        feedback: &'a PurchaseFeedback,
        epoch: u64,
        player: PlayerId,
        role: Role,
    ) -> Option<&'a PurchaseReceipt> {
        if self.scope_lost || !self.token.matches(epoch, player, role) {
            return None;
        }
        let action = outbox.purchase_action(self.token)?;
        let receipt = feedback.0.get(&player)?;
        if action.player != player
            || receipt.seq != action.seq
            || Some(receipt.seq) == self.prior_receipt
        {
            return None;
        }
        let same = match (&action.kind, &receipt.kind) {
            (ActionKind::Buy { item: a, .. }, PurchaseKind::Buy(b)) => a == b,
            (
                ActionKind::Upgrade {
                    vehicle: a,
                    path: p,
                },
                PurchaseKind::Upgrade(b, q),
            ) => a == b && p == q,
            _ => false,
        };
        same.then_some(receipt)
    }
    fn retry_allowed(
        &self,
        outbox: &Outbox,
        feedback: &PurchaseFeedback,
        epoch: u64,
        player: PlayerId,
        role: Role,
        connected: bool,
        now: f64,
    ) -> bool {
        let Some(action) = outbox.purchase_action(self.token) else {
            return false;
        };
        self.phase == PurchaseWait::Unknown
            && !self.scope_lost
            && role == Role::Guest
            && connected
            && self.token.matches(epoch, player, role)
            && action.player == player
            && feedback.0.get(&player).is_none_or(|r| r.seq < action.seq)
            && self
                .last_retry
                .is_none_or(|last| now - last >= PURCHASE_TIMEOUT_S)
    }
    fn poll(
        &mut self,
        outbox: &mut Outbox,
        feedback: &PurchaseFeedback,
        epoch: u64,
        player: PlayerId,
        role: Role,
        connected: bool,
        now: f64,
    ) -> PurchasePoll {
        if self.scope_lost
            || !self.token.matches(epoch, player, role)
            || !connected
            || !outbox.knows_purchase(self.token)
        {
            let first = !self.scope_lost;
            self.scope_lost = true;
            self.phase = PurchaseWait::Unknown;
            self.can_retry = false;
            // Old assigned requests must never be resent in a new connection;
            // even an unsent local queue entry is removed here or at begin_tick.
            outbox.finish_purchase(self.token);
            return if first {
                PurchasePoll::Unknown(format!(
                    "Verbindung/Welt gewechselt: Ausgang für {} unbekannt. Bestand prüfen; nicht automatisch erneut kaufen.",
                    self.title
                ))
            } else {
                PurchasePoll::Wait
            };
        }
        if let Some(receipt) = self.exact_receipt(outbox, feedback, epoch, player, role) {
            return PurchasePoll::Receipt(receipt.clone());
        }
        let assigned = outbox.purchase_action(self.token).map(|a| a.seq);
        let newer =
            assigned.is_some_and(|seq| feedback.0.get(&player).is_some_and(|r| r.seq > seq));
        let assignment_changed = self.observed_seq != assigned;
        self.observed_seq = assigned;
        let changed = (self.phase == PurchaseWait::Waiting
            && (newer || now - self.since >= PURCHASE_TIMEOUT_S))
            || (self.phase == PurchaseWait::Unknown && assignment_changed);
        if changed {
            self.phase = PurchaseWait::Unknown;
        }
        self.can_retry = self.retry_allowed(outbox, feedback, epoch, player, role, connected, now);
        if changed {
            let message = match assigned {
                Some(seq) => format!(
                    "Ausgang unbekannt: {} (#{}). Bestand prüfen. Keine Ablehnung bestätigt.",
                    self.title, seq
                ),
                None => format!(
                    "{} noch nicht nummeriert. Kein neuer Auftrag gesendet; Abbrechen möglich.",
                    self.title
                ),
            };
            PurchasePoll::Unknown(message)
        } else {
            PurchasePoll::Wait
        }
    }
    fn retry(
        &mut self,
        outbox: &mut Outbox,
        feedback: &PurchaseFeedback,
        epoch: u64,
        player: PlayerId,
        role: Role,
        connected: bool,
        now: f64,
    ) -> Option<u32> {
        if !self.retry_allowed(outbox, feedback, epoch, player, role, connected, now) {
            return None;
        }
        let seq = outbox.purchase_action(self.token)?.seq;
        if !outbox.retry_purchase(self.token, epoch, player, role) {
            return None;
        }
        self.last_retry = Some(now);
        self.can_retry = false;
        Some(seq)
    }
}
#[derive(Clone, Copy)]
struct Panel {
    language: LocalLanguage,
    root: Entity,
    money: Entity,
    list: Entity,
    message: Entity,
    recovery: Entity,
    close_caption: Entity,
}
fn sync_panel(
    mut commands: Commands,
    mode: Res<InputMode>,
    origin: Res<ShopOrigin>,
    prefs: Option<Res<Preferences>>,
    art: Res<ShopArt>,
    mut ui: ResMut<ShopUi>,
    focus: Res<InputFocus>,
    keys: Query<&WidgetKey>,
    scroll: Query<&ScrollPosition>,
) {
    let open = *mode == InputMode::Shop;
    let lang = locale::active(prefs.as_deref());
    match ui.panel {
        Some(panel) if !open || panel.language != lang => {
            let tab = ui.visible_tab.unwrap_or(ui.tab);
            if let Ok(position) = scroll.get(panel.list) {
                ui.scroll_by_tab.insert(tab, position.0);
            }
            if let Some(key) = focus
                .get()
                .and_then(|e| keys.get(e).ok())
                .filter(|key| key.0.starts_with("shop:tool:") || key.0.starts_with("shop-entry:"))
            {
                ui.focus_by_tab.insert(tab, key.0.clone());
            }
            commands.entity(panel.root).despawn();
            ui.panel = None;
            ui.visible_tab = None;
            ui.rows.clear();
        }
        None if open => {
            ui.panel = Some(spawn_panel(&mut commands, &art, *origin, lang));
            ui.rows.clear();
            ui.rebuild = true;
            ui.next_refresh = 0.;
        }
        Some(panel) if ui.visible_tab == Some(ui.tab) => {
            let tab = ui.tab;
            if let Ok(position) = scroll.get(panel.list) {
                ui.scroll_by_tab.insert(tab, position.0);
            }
            if let Some(key) = focus
                .get()
                .and_then(|e| keys.get(e).ok())
                .filter(|key| key.0.starts_with("shop:tool:") || key.0.starts_with("shop-entry:"))
            {
                ui.focus_by_tab.insert(tab, key.0.clone());
            }
        }
        _ => {}
    }
}
fn spawn_panel(
    commands: &mut Commands,
    art: &ShopArt,
    origin: ShopOrigin,
    lang: LocalLanguage,
) -> Panel {
    let money = commands.spawn(text_bundle("", TypeRole::Metric)).id();
    let message = commands
        .spawn((
            text_bundle("", TypeRole::Body),
            Node {
                min_height: px(32.),
                flex_shrink: 0.,
                padding: px(6.).all(),
                border: UiRect {
                    left: px(3.),
                    ..default()
                },
                ..default()
            },
            BackgroundColor(notice_colors(ShopNotice::Info).1),
            BorderColor::all(notice_colors(ShopNotice::Info).0),
        ))
        .id();
    let recovery = commands
        .spawn(Node {
            width: percent(100.),
            display: Display::None,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(8.),
            row_gap: px(4.),
            ..default()
        })
        .id();
    let (retry, _) = spawn_button(
        commands,
        art,
        lang.text("Gleiche Anfrage erneut senden", "Retry same request"),
        ShopButton::RetryPurchase,
        ButtonStyle::Secondary,
    );
    let (dismiss, _) = spawn_button(
        commands,
        art,
        lang.text(
            "Unklaren Auftrag nicht weiter verfolgen",
            "Dismiss uncertain order",
        ),
        ShopButton::DismissPurchase,
        ButtonStyle::Quiet,
    );
    commands.entity(recovery).add_children(&[retry, dismiss]);
    let header = commands
        .spawn(Node {
            width: percent(100.),
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: px(12.),
            row_gap: px(6.),
            ..default()
        })
        .id();
    let title = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2.),
            ..default()
        })
        .with_children(|h| {
            h.spawn(text_bundle(
                if origin == ShopOrigin::Workbench {
                    lang.text("STATION / WERKBANK", "STATION / WORKBENCH")
                } else {
                    lang.text("MISSION / MOBILER KATALOG", "MISSION / MOBILE CATALOGUE")
                },
                TypeRole::Overline,
            ));
            h.spawn(text_bundle(
                if origin == ShopOrigin::Workbench {
                    lang.text("Werkbank", "Workbench")
                } else {
                    lang.text("Ausrüstung", "Equipment")
                },
                TypeRole::Display,
            ));
        })
        .id();
    let account_text = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2.),
            ..default()
        })
        .with_child(text_bundle(
            lang.text("TEAMKONTO", "TEAM ACCOUNT"),
            TypeRole::Overline,
        ))
        .add_child(money)
        .id();
    let money_mark = commands
        .spawn(
            crate::ui::status_icons::StatusIcon::Money
                .bundle(crate::ui::status_icons::Variant::Ink, 28.),
        )
        .id();
    let account = commands
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(8.),
            ..default()
        })
        .add_children(&[money_mark, account_text])
        .id();
    let (close, close_caption) = spawn_button(
        commands,
        art,
        lang.text("Schließen [B / Esc]", "Close [B / Esc]"),
        ShopButton::Close,
        ButtonStyle::Quiet,
    );
    commands
        .entity(header)
        .add_children(&[title, account, close]);
    let tabs = commands.spawn(theme::row_node()).id();
    for (tab, name) in TABS {
        let (button, _) = spawn_button(
            commands,
            art,
            lang.text(
                name,
                match tab {
                    Tab::Werkzeuge => "Tools",
                    Tab::Ausruestung => "Equipment",
                    Tab::Fahrzeuge => "Vehicles",
                    Tab::Versorgung => "Supply",
                    Tab::Automatisierung => "Automation",
                },
            ),
            ShopButton::Tab(tab),
            ButtonStyle::Secondary,
        );
        commands.entity(tabs).add_child(button);
    }
    let list = commands
        .spawn((
            Node {
                width: percent(100.),
                min_width: px(0.),
                flex_direction: FlexDirection::Column,
                row_gap: px(10.),
                flex_grow: 1.,
                flex_basis: px(0.),
                min_height: px(0.),
                padding: px(4.).all(),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollArea,
        ))
        .id();
    let window = commands
        .spawn((
            ShopBook,
            ShellPanel,
            Name::new("Feldbuch · Werkbank/Mobiler Katalog"),
            Node {
                width: px(1080.),
                max_width: px(1080.),
                height: px(680.),
                max_height: percent(100.),
                min_width: px(0.),
                min_height: px(0.),
                padding: UiRect {
                    left: px(70.),
                    right: px(58.),
                    top: px(35.),
                    bottom: px(35.),
                },
                flex_direction: FlexDirection::Column,
                flex_shrink: 1.,
                row_gap: px(8.),
                ..default()
            },
            BackgroundColor(PAPER),
            art.image(ShopPicture::Book),
        ))
        .add_children(&[header, tabs, list, message, recovery])
        .id();
    let root = commands
        .spawn((
            Name::new("Shop"),
            TabGroup::modal(),
            DespawnOnExit(GameState::Playing),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(SHADE),
            GlobalZIndex(20),
        ))
        .add_child(window)
        .id();
    Panel {
        language: lang,
        root,
        money,
        list,
        message,
        recovery,
        close_caption,
    }
}
fn spawn_button(
    commands: &mut Commands,
    art: &ShopArt,
    text: &str,
    button: ShopButton,
    style: ButtonStyle,
) -> (Entity, Entity) {
    let label = commands
        .spawn((
            // The existing font-role loader supplies Fira Sans Bold.
            Text::new(text),
            TextFont::from_font_size(18.),
            TextColor(INK),
            TypeRole::Heading,
            Pickable::IGNORE,
            ButtonCaption,
            theme::button_caption_layout(text),
            theme::button_caption_node(),
        ))
        .id();
    let (mut node, _, _, styled, hovered) = theme::button_node(style);
    node.min_height = px(48.);
    node.padding = UiRect::axes(px(16.), px(9.));
    node.column_gap = px(6.);
    node.border = UiRect::all(px(1.));
    let picture = shop_picture(style, false, false, false);
    let entity = commands
        .spawn((
            button,
            WidgetButton,
            TabIndex(0),
            WidgetKey(format!("shop:{button:?}")),
            node,
            styled,
            hovered,
            art.image(picture),
            BackgroundColor(fallback_button_fill(picture)),
            BorderColor::all(SECONDARY_INK),
            Outline::new(px(2.), px(1.), Color::NONE),
        ))
        .add_child(label)
        .id();
    commands.spawn((
        ShopFocusRing(entity),
        ChildOf(entity),
        art.image(ShopPicture::Focus),
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            top: px(0.),
            left: px(0.),
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
    ));
    (entity, label)
}
fn is_trade(click: &Click) -> bool {
    matches!(
        click,
        Click::Buy(..) | Click::Upgrade(..) | Click::Build(..)
    )
}
fn spawn_row(
    commands: &mut Commands,
    server: &AssetServer,
    art: &ShopArt,
    stock: &Stock,
    list: Entity,
    index: usize,
    row: Row,
    pending: bool,
) -> RowView {
    let heading = row.is_heading();
    let title = commands
        .spawn(text_bundle(
            &row.title,
            if heading {
                TypeRole::Overline
            } else {
                TypeRole::Heading
            },
        ))
        .id();
    let mut labels = Vec::new();
    let mut quotes = Vec::new();
    let preview = stock.preview(&row);
    let detail = if heading {
        None
    } else {
        Some(
            commands
                .spawn(text_bundle(&row.detail, TypeRole::Body))
                .id(),
        )
    };
    if heading {
        commands.entity(list).add_child(title);
        return RowView {
            row,
            title,
            detail,
            labels,
            quotes,
            preview,
        };
    }
    let card = commands
        .spawn((
            Node {
                width: percent(100.),
                min_width: px(0.),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                flex_shrink: 0.,
                column_gap: px(16.),
                row_gap: px(10.),
                padding: px(11.).all(),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::px(5., 5., 5., 5.),
                ..default()
            },
            BackgroundColor(MINT),
            BorderColor::all(SECONDARY_INK),
        ))
        .id();
    // Icon/model belongs to its real item description. At a narrow
    // viewport the whole action column wraps below that group rather than
    // squeezing a label or separating it from its equipment illustration.
    let description = commands
        .spawn(Node {
            flex_basis: px(430.),
            min_width: px(0.),
            max_width: percent(100.),
            flex_grow: 1.,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(12.),
            row_gap: px(8.),
            ..default()
        })
        .id();
    if let Some(preview) = &preview {
        let anchor = IconMotionAnchor(
            row.entries
                .iter()
                .map(|entry| entry_key(&entry.click))
                .collect(),
        );
        let image = match preview {
            // Fixed square icon in normal layout; the foundation selects the raster tier
            // from actual device pixels. No 156:113 stretch or painted thumbnail backdrop.
            CatalogPreview::Illustration(key) => commands
                .spawn((icon_node("equipment", key, EQUIPMENT_PX), anchor))
                .id(),
            CatalogPreview::Model(path) => commands
                .spawn((
                    ImageNode::new(server.load(path.clone())),
                    Node {
                        // All shipped catalogue model renders are 260x188.
                        // Preserve the actual source aspect, no square crop.
                        width: px(MODEL_WIDTH_PX),
                        height: px(MODEL_HEIGHT_PX),
                        flex_shrink: 0.,
                        border_radius: BorderRadius::all(px(5.)),
                        ..default()
                    },
                    Pickable::IGNORE,
                    anchor,
                    icon_motion::backing(),
                ))
                .id(),
        };
        commands.entity(description).add_child(image);
    }
    let text_column = commands
        .spawn(Node {
            min_width: px(0.),
            max_width: percent(100.),
            flex_grow: 1.,
            flex_basis: px(210.),
            flex_direction: FlexDirection::Column,
            row_gap: px(5.),
            ..default()
        })
        .add_child(title)
        .id();
    if let Some(detail) = detail {
        commands.entity(text_column).add_child(detail);
    }
    if preview.is_none() {
        commands.entity(text_column).with_child(text_bundle(
            stock.language().text(
                "Modellvorschau noch nicht verfügbar",
                "Model preview not available yet",
            ),
            TypeRole::Caption,
        ));
    }
    commands.entity(description).add_child(text_column);
    let actions = commands
        .spawn(Node {
            min_width: px(0.),
            max_width: percent(100.),
            flex_basis: px(320.),
            flex_grow: 1.,
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            ..default()
        })
        .id();
    for (i, entry) in row.entries.iter().enumerate() {
        let style = if is_trade(&entry.click) {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Secondary
        };
        let (button, label) = spawn_button(
            commands,
            art,
            &stock.caption(entry),
            ShopButton::Entry(index, i),
            style,
        );
        // Same card/action identity before and after authority confirmation.
        commands
            .entity(button)
            .insert(WidgetKey(entry_key(&entry.click)));
        let quote = commands
            .spawn(text_bundle(
                stock.quote_copy(entry,pending),
                TypeRole::Caption,
            ))
            .insert(TextColor(quote_ink(entry, pending)))
            .id();
        commands.entity(actions).add_children(&[button, quote]);
        labels.push(label);
        quotes.push(quote);
    }
    commands.entity(card).add_children(&[description, actions]);
    commands.entity(list).add_child(card);
    RowView {
        row,
        title,
        detail,
        labels,
        quotes,
        preview,
    }
}

/// Gleicht das offene Fenster mit dem Spielstand ab. Im Normalfall ändern sich
/// nur Texte; neue Entities gibt es bei anderem Aufbau und nie, solange die
/// Maustaste unten ist. So geht kein Klick verloren.
fn purchase_status(
    real: Res<Time<Real>>,
    mut cues: ResMut<IconMotionCues>,
    local: Res<LocalPlayer>,
    scope: (Res<Role>, Res<SnapshotEpoch>, Option<Res<NetStatus>>),
    mut outbox: ResMut<Outbox>,
    mut ui: ResMut<ShopUi>,
    mut signals: ResMut<UiSignals>,
    feedback: Res<PurchaseFeedback>,
    mut toasts: ResMut<Toasts>,
    ledger:Option<Res<Ledger>>,
    prefs:Option<Res<Preferences>>,
) {
    let (role, epoch, net) = scope;
    let now = real.elapsed_secs_f64();
    let Some(pending) = ui.pending.as_mut() else {
        return;
    };
    match pending.poll(
        &mut outbox,
        &feedback,
        epoch.0,
        local.0,
        *role,
        purchase_connected(*role, net.as_deref()),
        now,
    ) {
        PurchasePoll::Wait => {}
        PurchasePoll::Unknown(message) => {
            // No host rejection or success is known. Keep the actual order
            // identity, no reject animation/sound, no automatic second buy.
            ui.message_kind = ShopNotice::Unknown;
            ui.message = message;
            if ui.panel.is_none() {
                toasts.0.push(ui.message.clone());
            }
            ui.next_refresh = 0.;
        }
        PurchasePoll::Receipt(receipt) => {
            let pending = ui.pending.take().unwrap();
            outbox.finish_purchase(pending.token);
            let title = pending.title;
            let success = receipt.reason.is_none();
            let kind = if !success {
                CueKind::Reject
            } else if matches!(&pending.click,Click::Buy(item)if item.category==Category::Werkzeug)
            {
                CueKind::Unlock
            } else {
                CueKind::Purchase
            };
            cues.receipt(entry_key(&pending.click), receipt.seq, kind, now);
            ui.message_kind = if success {
                ShopNotice::Confirmed
            } else {
                ShopNotice::Error
            };
            ui.message = match receipt.reason {
                None => format!("Bestätigt: {title}"),
                Some(reason) => format!("{title}: {reason}"),
            };
            let free=success&&ledger.as_deref().is_some_and(Ledger::sandbox_unlimited);
            ui.zero_debit_message=free.then(||(epoch.0,ui.message.clone()));
            if ui.panel.is_none() {
                let lang=locale::active(prefs.as_deref());
                toasts.0.push(if free{receipt_copy(lang,&ui.message,true)}else{ui.message.clone()});
            }
            signals.emit(if success {
                UiSignal::Purchase
            } else {
                UiSignal::Reject
            });
            ui.next_refresh = 0.;
        }
    }
}
/// Bauten werden außerhalb des Shops bestätigt; Ergebnis ebenfalls lokal sichtbar.
fn placement_feedback(
    local: Res<LocalPlayer>,
    feedback: Res<PurchaseFeedback>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    mut seen: Local<(Option<(u64, PlayerId)>, Option<u32>)>,
    mut signals: ResMut<UiSignals>,
    mut toasts: ResMut<Toasts>,
    ledger:Option<Res<Ledger>>,
    prefs:Option<Res<Preferences>>,
) {
    let current_epoch = epoch.map_or(0, |e| e.0);
    let scope = Some((current_epoch, local.0));
    if seen.0 != scope {
        *seen = (scope, feedback.0.get(&local.0).map(|r| r.seq));
        return;
    }
    let Some(receipt) = feedback.0.get(&local.0) else {
        return;
    };
    if seen.1 == Some(receipt.seq) {
        return;
    }
    seen.1 = Some(receipt.seq);
    if matches!(receipt.kind, PurchaseKind::Place(_)) {
        if let Some(reason) = &receipt.reason {
            toasts.0.push(format!("Bau abgelehnt: {reason}"));
            signals.emit(UiSignal::Reject);
        } else {
            if ledger.as_deref().is_some_and(Ledger::sandbox_unlimited){
                let lang=locale::active(prefs.as_deref());
                toasts.0.push(lang.text("Sandbox: Bau bestätigt · Abbuchung 0,00","Sandbox: construction confirmed · charged 0.00").into());
            }
            signals.emit(UiSignal::Purchase);
        }
    }
}

/// A disabled purchase is intentionally not a keyboard tab stop, but its
/// explanation and price must still be readable. Scroll independently of
/// focus with native paging keys (without artificially allowing purchases).
fn scroll_catalog(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    ui: Res<ShopUi>,
    mut areas: Query<(&ComputedNode, &mut ScrollPosition)>,
    frame: Option<Res<ControllerFrame>>,
) {
    if *mode != InputMode::Shop {
        return;
    }
    let Some(panel) = ui.panel else {
        return;
    };
    let Ok((node, mut scroll)) = areas.get_mut(panel.list) else {
        return;
    };
    let visible = node.size().y * node.inverse_scale_factor;
    let max = ((node.content_size().y - node.size().y) * node.inverse_scale_factor).max(0.);
    let pressed = |action| {
        frame
            .as_ref()
            .is_some_and(|f| f.context == ControllerContext::Shop && f.pressed(action))
    };
    let delta = if keys.just_pressed(KeyCode::PageDown) || pressed(ControlAction::PageDown) {
        visible * 0.82
    } else if keys.just_pressed(KeyCode::PageUp) || pressed(ControlAction::PageUp) {
        -visible * 0.82
    } else if keys.just_pressed(KeyCode::ArrowDown) {
        58.
    } else if keys.just_pressed(KeyCode::ArrowUp) {
        -58.
    } else {
        0.
    };
    if keys.just_pressed(KeyCode::Home) {
        scroll.y = 0.;
    } else if keys.just_pressed(KeyCode::End) {
        scroll.y = max;
    } else if delta != 0. {
        scroll.y = (scroll.y + delta).clamp(0., max);
    }
}
/// Native catalogue buttons are the same observers used by mouse and keyboard.
fn controller_tab(
    mut commands: Commands,
    mode: Res<InputMode>,
    frame: Option<Res<ControllerFrame>>,
    ui: Res<ShopUi>,
    buttons: Query<(Entity, &ShopButton), Without<InteractionDisabled>>,
) {
    if *mode != InputMode::Shop {
        return;
    }
    let Some(f) = frame
        .as_ref()
        .filter(|f| f.context == ControllerContext::Shop)
    else {
        return;
    };
    let d = f.pressed(ControlAction::UiValueUp) as i8 - f.pressed(ControlAction::UiValueDown) as i8;
    if d == 0 {
        return;
    }
    let current = TABS.iter().position(|(t, _)| *t == ui.tab).unwrap_or(0);
    let next = TABS[(current as isize + d as isize).rem_euclid(TABS.len() as isize) as usize].0;
    if let Some((entity, _)) = buttons
        .iter()
        .find(|(_, b)| matches!(**b, ShopButton::Tab(tab) if tab == next))
    {
        commands.trigger(Activate { entity });
    }
}
/// Keep control glyphs live; no new quote, order or UI model is introduced.
fn controller_captions(
    ui: Res<ShopUi>,
    frame: Option<Res<ControllerFrame>>,
    config: Option<Res<GamepadConfig>>,
    mut texts: Query<&mut Text>,
) {
    let Some(panel) = ui.panel else {
        return;
    };
    let Some((f, c)) = frame.as_deref().zip(config.as_deref()) else {
        return;
    };
    let lang = panel.language;
    let close = f.ui_symbol(c, ControlAction::Back, "B / Esc");
    if let Ok(mut caption) = texts.get_mut(panel.close_caption) {
        caption.set_if_neq(Text::new(format!(
            "{} [{close}]",
            lang.text("Schließen", "Close")
        )));
    }
    if ui.message.is_empty() && matches!(f.glyphs, InputGlyphs::Controller(_)) {
        let nav = |a| f.ui_symbol(c, a, "");
        if let Ok(mut hint) = texts.get_mut(panel.message) {
            hint.set_if_neq(Text::new(format!(
                "{} · {}/{} {} · {}/{} {} · {} {}",
                lang.text("Host bestätigt Kauf", "Host confirms purchases"),
                nav(ControlAction::UiPrevious),
                nav(ControlAction::UiNext),
                lang.text("Fokus", "focus"),
                nav(ControlAction::UiValueDown),
                nav(ControlAction::UiValueUp),
                lang.text("Reiter", "tabs"),
                nav(ControlAction::UiActivate),
                lang.text("Auswählen", "select")
            )));
        }
    } else if ui.message.is_empty() {
        // Restore immediately on keyboard/mouse device change, independent of price tick.
        if let Ok(mut hint) = texts.get_mut(panel.message) {
            hint.set_if_neq(Text::new(lang.text(
                "Kauf bestätigt der Host · Mausrad oder Bild ↑/↓: blättern",
                "Host confirms purchases · Mouse wheel or Page Up/Down to scroll",
            )));
        }
    }
}
fn refresh_panel(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    server: Res<AssetServer>,
    art: Res<ShopArt>,
    stock: Stock,
    mut ui: ResMut<ShopUi>,
    mut texts: Query<&mut Text>,
    mut colors: Query<&mut TextColor>,
    mut notice_backgrounds: Query<(&mut BackgroundColor, &mut BorderColor)>,
    mut scroll: Query<&mut ScrollPosition>,
    keys: Query<&WidgetKey>,
    focus: Res<InputFocus>,
    mut nodes: Query<&mut Node>,
) {
    let Some(panel) = ui.panel else {
        return;
    };
    let lang = stock.language();
    let now = time.elapsed_secs();
    if !ui.rebuild && now < ui.next_refresh {
        return;
    }
    ui.next_refresh = now + REFRESH_S;
    let ui = &mut *ui;
    let mut set = |entity: Entity, text: &str| {
        if let Ok(mut old) = texts.get_mut(entity) {
            old.set_if_neq(Text::new(text));
        }
    };
    // Never round up the live budget: the host remains the source of truth.
    let live = stock.ledger.money;
    let precision = if live < 0.01 { 10000. } else { 100. };
    let balance = (live * precision + 1e-8).floor() / precision;
    let balance=locale::numeric_de(lang,exact_money(balance));
    let balance=if stock.sandbox_charge(){
        localized!(lang,"Sandbox · frei | Konto {balance}","Sandbox · free | balance {balance}")
    }else{balance};
    set(panel.money, &balance);
    if let Ok(mut node) = nodes.get_mut(panel.recovery) {
        let display = if ui
            .pending
            .as_ref()
            .is_some_and(|p| p.phase == PurchaseWait::Unknown)
        {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    if ui.pending.is_none()
        && ui.message_kind != ShopNotice::Unknown
        && let Some(unlock) = ui.unlock_notice.take()
    {
        ui.message = unlock;
        ui.zero_debit_message=None;
        ui.message_kind = ShopNotice::Confirmed;
    }
    let notice = if ui.message.is_empty() {
        lang.text(
            "Kauf bestätigt der Host · Mausrad oder Bild ↑/↓: blättern",
            "Host confirms purchases · Mouse wheel or Page Up/Down to scroll",
        )
        .to_owned()
    } else {
        let free=stock.sandbox_charge()&&ui.message_kind==ShopNotice::Confirmed&&
            ui.zero_debit_message.as_ref().is_some_and(|(epoch,message)|
                stock.epoch.as_deref().is_some_and(|e|e.0==*epoch)&&message==&ui.message);
        receipt_copy(lang,&ui.message,free)
    };
    set(panel.message, &notice);
    let (notice_ink, notice_fill) = notice_colors(ui.message_kind);
    if let Ok(mut color) = colors.get_mut(panel.message) {
        color.set_if_neq(TextColor(notice_ink));
    }
    if let Ok((mut fill, mut border)) = notice_backgrounds.get_mut(panel.message) {
        fill.set_if_neq(BackgroundColor(notice_fill));
        border.set_if_neq(BorderColor::all(notice_ink));
    }
    let mut rows = stock.rows(ui.tab);
    if rows.iter().all(|row| row.is_heading()) {
        rows.push(Row::heading(lang.text(
            "Hier gibt es noch nichts zu kaufen.",
            "Nothing to purchase here yet.",
        )));
    }
    let same = !ui.rebuild
        && rows.len() == ui.rows.len()
        && rows
            .iter()
            .zip(&ui.rows)
            .all(|(new, old)| new.same_layout(&old.row) && stock.preview(new) == old.preview);
    if same {
        for (new, view) in rows.into_iter().zip(&mut ui.rows) {
            set(view.title, &new.title);
            if let Some(detail) = view.detail {
                set(detail, &new.detail);
            }
            for ((entry, label), quote) in new.entries.iter().zip(&view.labels).zip(&view.quotes) {
                set(*label, &stock.caption(entry));
                set(*quote,&stock.quote_copy(entry,ui.pending.is_some()));
                if let Ok(mut color) = colors.get_mut(*quote) {
                    color.set_if_neq(TextColor(quote_ink(entry, ui.pending.is_some())));
                }
            }
            view.row = new;
        }
        return;
    }
    if mouse.pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left) {
        return;
    }
    let focused_key = focus
        .get()
        .and_then(|e| keys.get(e).ok())
        .map(|key| key.0.clone());
    let switching = ui.visible_tab != Some(ui.tab);
    if switching {
        if let Some(old) = ui.visible_tab {
            if let Ok(position) = scroll.get(panel.list) {
                ui.scroll_by_tab.insert(old, position.0);
            }
            if let Some(key) = focused_key
                .as_ref()
                .filter(|key| key.starts_with("shop:tool:") || key.starts_with("shop-entry:"))
            {
                ui.focus_by_tab.insert(old, key.clone());
            }
        }
        if let Ok(mut position) = scroll.get_mut(panel.list) {
            position.0 = ui.scroll_by_tab.get(&ui.tab).copied().unwrap_or_default();
        }
    }
    let target = if switching {
        ui.focus_by_tab
            .get(&ui.tab)
            .cloned()
            .or_else(|| focused_key.filter(|key| key.starts_with("shop:Tab")))
    } else {
        focused_key
    };
    let fallback = format!("shop:{:?}", ShopButton::Tab(ui.tab));
    let pending = ui.pending.is_some();
    ui.visible_tab = Some(ui.tab);
    ui.rebuild = false;
    commands.entity(panel.list).despawn_children();
    ui.rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            spawn_row(
                &mut commands,
                &server,
                &art,
                &stock,
                panel.list,
                i,
                row,
                pending,
            )
        })
        .collect();
    // Deferred lookup runs after the cards have been instantiated. If a once
    // bought item changes action from Buy to Equip, the exact WidgetKey stays.
    commands.queue(move |world: &mut World| {
        let mut query = world.query::<(Entity, &WidgetKey)>();
        let found = target
            .as_ref()
            .and_then(|wanted| {
                query
                    .iter(world)
                    .find(|(_, key)| &key.0 == wanted)
                    .map(|(e, _)| e)
            })
            .or_else(|| {
                query
                    .iter(world)
                    .find(|(_, key)| key.0 == fallback)
                    .map(|(e, _)| e)
            });
        if let Some(entity) = found {
            world
                .resource_mut::<InputFocus>()
                .set(entity, FocusCause::Navigated);
        }
    });
}
fn style_buttons(
    mut commands: Commands,
    ui: Res<ShopUi>,
    mut buttons: Query<(
        Entity,
        &ShopButton,
        &mut StyledButton,
        Has<InteractionDisabled>,
    )>,
) {
    for (entity, button, mut style, disabled) in &mut buttons {
        let (next, blocked) = match *button {
            ShopButton::Tab(tab) => (
                if tab == ui.tab {
                    ButtonStyle::Selected
                } else {
                    ButtonStyle::Secondary
                },
                false,
            ),
            ShopButton::Close => (ButtonStyle::Quiet, false),
            ShopButton::RetryPurchase => (
                ButtonStyle::Secondary,
                !ui.pending
                    .as_ref()
                    .is_some_and(|p| p.phase == PurchaseWait::Unknown && p.can_retry),
            ),
            ShopButton::DismissPurchase => (
                ButtonStyle::Quiet,
                !ui.pending
                    .as_ref()
                    .is_some_and(|p| p.phase == PurchaseWait::Unknown),
            ),
            ShopButton::Entry(row, i) => {
                match ui.rows.get(row).and_then(|r| r.row.entries.get(i)) {
                    Some(entry) => (
                        if is_trade(&entry.click) {
                            ButtonStyle::Primary
                        } else {
                            ButtonStyle::Secondary
                        },
                        entry.blocked.is_some() || (ui.pending.is_some() && is_trade(&entry.click)),
                    ),
                    None => (ButtonStyle::Secondary, true),
                }
            }
        };
        if style.0 != next {
            style.0 = next;
        }
        if blocked != disabled {
            let mut e = commands.entity(entity);
            if blocked {
                e.insert(InteractionDisabled).remove::<TabIndex>();
            } else {
                e.remove::<InteractionDisabled>().insert(TabIndex(0));
            }
        }
    }
}

/// Knopf ausgelöst: Action losschicken. Ob sie gilt, entscheidet der Host.
fn on_activate(
    activate: On<Activate>,
    buttons: Query<&ShopButton, Without<InteractionDisabled>>,
    grid: Option<Res<PlanetGrid>>,
    stock: Stock,
    real: Res<Time<Real>>,
    scope: (Res<Role>, Res<SnapshotEpoch>, Option<Res<NetStatus>>),
    feedback: Res<PurchaseFeedback>,
    mut signals: ResMut<UiSignals>,
    mut ui: ResMut<ShopUi>,
    mut mode: ResMut<InputMode>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut build: ResMut<BuildMode>,
    mut outbox: ResMut<Outbox>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if *mode != InputMode::Shop {
        return;
    }
    let (role, epoch, net) = scope;
    let connected = purchase_connected(*role, net.as_deref());
    let now = real.elapsed_secs_f64();
    let (row, i) = match *button {
        ShopButton::Close => {
            mouse.reset(MouseButton::Left);
            *mode = InputMode::Play;
            signals.emit(UiSignal::Back);
            return;
        }
        ShopButton::Tab(tab) => {
            if ui.tab != tab {
                ui.tab = tab;
                ui.rebuild = true;
                if ui.pending.is_none() {
                    ui.message.clear();
                    ui.message_kind = ShopNotice::Info;
                }
                signals.emit(UiSignal::Activate);
            }
            return;
        }
        ShopButton::RetryPurchase => {
            if let Some(seq) = ui.pending.as_mut().and_then(|p| {
                p.retry(
                    &mut outbox,
                    &feedback,
                    epoch.0,
                    stock.local.0,
                    *role,
                    connected,
                    now,
                )
            }) {
                ui.message_kind = ShopNotice::Unknown;
                ui.message = format!(
                    "Gleiche Anfrage #{seq} erneut vorgemerkt. Ausgang weiterhin unbekannt; kein neuer Kauf."
                );
                ui.next_refresh = 0.;
                signals.emit(UiSignal::Activate);
            }
            return;
        }
        ShopButton::DismissPurchase => {
            if ui
                .pending
                .as_ref()
                .is_some_and(|p| p.phase == PurchaseWait::Unknown)
            {
                let p = ui.pending.take().unwrap();
                let unsent =
                    outbox.knows_purchase(p.token) && outbox.purchase_action(p.token).is_none();
                outbox.finish_purchase(p.token);
                if unsent {
                    ui.message_kind = ShopNotice::Info;
                    ui.message =
                        "Nicht nummerierte Anfrage abgebrochen. Kein Auftrag gesendet.".into();
                } else {
                    ui.message_kind = ShopNotice::Unknown;
                    ui.message = format!(
                        "Ausgang für {} weiterhin unbekannt. Bestand/Konto prüfen. Ein neuer Kauf ist ein zusätzlicher neuer Auftrag.",
                        p.title
                    );
                }
                ui.next_refresh = 0.;
                signals.emit(UiSignal::Activate);
            }
            return;
        }
        ShopButton::Entry(row, i) => (row, i),
    };
    // Ein Reiterwechsel ist unterwegs: Die Zeilen gehören noch zum alten.
    if ui.rebuild {
        return;
    }
    let Some((title, entry)) = ui
        .rows
        .get(row)
        .and_then(|view| Some((view.row.title.clone(), view.row.entries.get(i)?.clone())))
    else {
        return;
    };
    ui.next_refresh = 0.0;
    // A grant can change after the displayed row was built. Re-check the
    // real replicated guest permission at activation; host validates again.
    if let Some(reason) = stock.sandbox_vehicle_denial(&entry.click).or(entry.blocked) {
        ui.message = reason.into();
        ui.message_kind = ShopNotice::Error;
        signals.emit(UiSignal::Reject);
        return;
    }
    let (Some(grid), Some(player)) = (grid, stock.players.get(stock.local.0)) else {
        return;
    };
    let up = player.pose.pos.normalize_or(DVec3::Z);
    let here = grid.hex_at(up);
    let purchase = matches!(&entry.click, Click::Buy(..) | Click::Upgrade(..));
    if purchase || matches!(&entry.click, Click::Build(_)) {
        if let Some(pending) = ui.pending.as_ref() {
            let unknown = pending.phase == PurchaseWait::Unknown;
            ui.message = if unknown {
                "Vorigen Auftrag mit unbekanntem Ausgang zuerst klären.".into()
            } else {
                "Vorherigen Auftrag abwarten.".into()
            };
            ui.message_kind = if unknown {
                ShopNotice::Unknown
            } else {
                ShopNotice::Pending
            };
            return;
        }
        if purchase && !connected {
            ui.message = "Verbindung nicht bereit. Kein Kaufauftrag gesendet.".into();
            ui.message_kind = ShopNotice::Info;
            return;
        }
    }
    let clicked = entry.click.clone();
    // Pending requests retain canonical German display copy and immutable
    // Click identity rather than a title tied to the locale at click time.
    // The local UI translates the notice at display time.
    let title = match &clicked {
        Click::Buy(item) => locale::equipment(LocalLanguage::De, &item.key),
        Click::Equip(key) => locale::equipment(LocalLanguage::De, key),
        Click::Upgrade(id, _) | Click::Driver(id, _) => stock
            .fleet
            .all
            .get(id)
            .map(|v| vehicle_name_localized(LocalLanguage::De, v))
            .unwrap_or(title),
        Click::Robot(id, _) => stock
            .robots
            .all
            .get(id)
            .map(|r| {
                format!(
                    "{} {}",
                    locale::equipment(LocalLanguage::De, &r.key),
                    r.id.0
                )
            })
            .unwrap_or(title),
        _ => title,
    };
    let (kind, message) = match entry.click {
        Click::Build(kind) => {
            *build = kind;
            *mode = InputMode::Play;
            mouse.reset(MouseButton::Left);
            signals.emit(UiSignal::Activate);
            return;
        }
        Click::Buy(item) => (
            ActionKind::Buy {
                item,
                at: point_ahead(
                    &player.pose,
                    grid.radius(),
                    stock.values.bewegung.interaktion_m,
                ),
            },
            format!("Kauf angefragt: {title} · warte auf Host"),
        ),
        Click::Equip(key) => (
            ActionKind::SelectTool(key),
            format!("Ausrüsten angefragt: {title}"),
        ),
        Click::Upgrade(vehicle, path) => (
            ActionKind::Upgrade { vehicle, path },
            format!("Ausbau angefragt: {title} · warte auf Host"),
        ),
        Click::Robot(robot, assign) => (
            ActionKind::AssignRobot {
                robot,
                hex: assign.then_some(here),
            },
            assigned(&title, assign, here),
        ),
        Click::Driver(vehicle, assign) => (
            ActionKind::AssignDriver {
                vehicle,
                hex: assign.then_some(here),
            },
            assigned(&title, assign, here),
        ),
    };
    if purchase {
        let Some(pending) = PendingPurchase::enqueue(
            &mut outbox,
            clicked,
            kind,
            title.clone(),
            now,
            epoch.0,
            stock.local.0,
            *role,
            &feedback,
        ) else {
            ui.message =
                "Kaufauftrag konnte lokal nicht vorbereitet werden. Nichts gesendet.".into();
            ui.message_kind = ShopNotice::Error;
            signals.emit(UiSignal::Reject);
            return;
        };
        ui.pending = Some(pending);
    } else {
        outbox.push(kind);
    }
    signals.emit(UiSignal::Activate);
    ui.zero_debit_message=None;
    ui.message_kind = if purchase {
        ShopNotice::Pending
    } else {
        ShopNotice::Info
    };
    ui.message = message;
}

fn assigned(title: &str, assign: bool, hex: HexId) -> String {
    if assign {
        format!("{title}: Auftrag für Feld {}", hex.0)
    } else {
        format!("{title}: abberufen")
    }
}

/// Gewünschter Oberflächenpunkt in Blickrichtung, kein bereits genehmigter
/// Stellplatz. Der Host prüft insbesondere Roboterplätze vor der Abbuchung.
pub(crate) fn point_ahead(pose: &PlayerPose, radius: f64, distance_m: f64) -> DVec3 {
    let up = pose.pos.normalize_or(DVec3::Z);
    let forward = pose
        .look
        .reject_from_normalized(up)
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let angle = distance_m / radius;
    (up * angle.cos() + forward * angle.sin()) * radius
}

#[cfg(test)]
#[path = "shop_progression_tests.rs"]
mod progression_tests;

#[cfg(test)]
mod receipt_tests {
    use super::*;
    #[test]
    fn quittung_eindeutig_und_behaelt_urspruenglichen_erfolg() {
        let mut f = PurchaseFeedback::default();
        let action = Action {
            player: PlayerId::GUEST,
            seq: 7,
            kind: ActionKind::Buy {
                item: ItemKey {
                    category: Category::Werkzeug,
                    key: "feuerstock".into(),
                },
                at: DVec3::Y,
            },
        };
        f.record(&action, &Ok::<(), &str>(()));
        f.record(&action, &Err::<(), _>("Doppelte Buchung"));
        assert!(f.0[&PlayerId::GUEST].reason.is_none());
        let later = Action { seq: 8, ..action };
        f.record(&later, &Err::<(), _>("Nicht genug Teamgeld."));
        assert_eq!(
            f.0[&PlayerId::GUEST].reason.as_deref(),
            Some("Nicht genug Teamgeld.")
        );
    }
}

#[cfg(test)]
mod scanner_purchase_tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        planet::{ice::IceWorld, volume_round::VolumeRound},
        ui::ice_scanner as scan,
    };

    fn request(player: PlayerId, seq: u32, key: &str) -> Action {
        Action {
            player,
            seq,
            kind: ActionKind::Buy {
                item: ItemKey {
                    category: Category::Ausruestung,
                    key: key.into(),
                },
                at: DVec3::Y,
            },
        }
    }
    fn tick(app: &mut App, actions: Vec<Action>) {
        app.world_mut().resource_mut::<TickActions>().0 = actions;
        app.world_mut().run_schedule(Update);
    }

    #[test]
    fn actual_guest_team_scanner_buy_contiguous_duplicate_and_legacy_gates() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let prices = profile.strata.scanner_preise;
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut players = Players::default();
        for (id, dir) in [(PlayerId::HOST, DVec3::Y), (PlayerId::GUEST, DVec3::X)] {
            players.join(
                id,
                PlayerPose {
                    pos: dir * grid.radius(),
                    look: -dir,
                },
            );
        }
        let mut ledger = Ledger::default();
        // Test-only purchasing budget, no false claim that income was earned.
        ledger.money = prices.iter().sum::<f64>() + 10.0;
        let initial = ledger.money;
        let mut stock = Inventory::default();
        stock.tools.insert("atem".into());
        let mut app = App::new();
        app.insert_resource(values)
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(players)
            .insert_resource(ledger)
            .insert_resource(stock)
            .init_resource::<TickActions>()
            .init_resource::<PurchaseFeedback>()
            .add_systems(Update, apply_tool_actions);

        tick(&mut app, vec![request(PlayerId::GUEST, 1, "scanner_3")]);
        assert_eq!(scan::level(app.world().resource::<Inventory>()), 1);
        assert!(
            app.world().resource::<PurchaseFeedback>().0[&PlayerId::GUEST]
                .reason
                .is_some()
        );
        assert_eq!(app.world().resource::<Ledger>().money, initial);

        tick(
            &mut app,
            vec![
                request(PlayerId::GUEST, 2, "scanner_2"),
                request(PlayerId::HOST, 1, "scanner_2"),
            ],
        );
        assert_eq!(scan::level(app.world().resource::<Inventory>()), 2);
        assert_eq!(app.world().resource::<Ledger>().money, initial - prices[0]);
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            assert!(
                app.world().resource::<PurchaseFeedback>().0[&id]
                    .reason
                    .is_none()
            );
            assert_eq!(
                app.world().resource::<Players>().get(id).unwrap().tool,
                "atem"
            );
        }
        tick(&mut app, vec![request(PlayerId::GUEST, 3, "scanner_5")]);
        assert_eq!(scan::level(app.world().resource::<Inventory>()), 2);
        tick(
            &mut app,
            vec![
                request(PlayerId::GUEST, 4, "scanner_3"),
                request(PlayerId::GUEST, 5, "scanner_4"),
                request(PlayerId::GUEST, 6, "scanner_5"),
            ],
        );
        let stock = app.world().resource::<Inventory>();
        assert!(scan::valid_keys(&stock.tools));
        assert_eq!(scan::level(stock), 5);
        let bytes = postcard::to_stdvec(stock).unwrap();
        let received: Inventory = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(scan::level(&received), 5);
        let money = app.world().resource::<Ledger>().money;
        assert!((money - 10.0).abs() < 1e-8);
        tick(
            &mut app,
            vec![
                request(PlayerId::GUEST, 6, "scanner_5"),
                request(PlayerId::HOST, 2, "scanner_5"),
            ],
        );
        assert_eq!(app.world().resource::<Ledger>().money, money);

        // A genuine old surface-mode world cannot authorize scanner keys.
        let legacy = IceWorld::new(app.world().resource::<PlanetGrid>(), 98.0);
        app.world_mut().insert_resource(legacy);
        app.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .retain(|k| k == "atem");
        tick(&mut app, vec![request(PlayerId::GUEST, 7, "scanner_2")]);
        assert_eq!(scan::level(app.world().resource::<Inventory>()), 1);
        assert_eq!(app.world().resource::<Ledger>().money, money);
        assert!(
            app.world().resource::<PurchaseFeedback>().0[&PlayerId::GUEST]
                .reason
                .as_ref()
                .unwrap()
                .contains("Volumen")
        );
    }
}

#[cfg(test)]
mod catalog_ui_tests {
    use super::*;
    #[test]
    fn e121_shop_real_native_controller_activation_preserves_purchase_identity() {
        use crate::input::gamepad::{PadControl, producer_fixture as f};
        use bevy::ecs::system::RunSystemOnce;
        let mut a = f::app(Role::Guest);
        a.insert_resource(Time::<()>::default())
            .insert_resource(NetStatus::Connected)
            .insert_resource(PlanetGrid::new(300., 2000.))
            .init_resource::<InputFocus>()
            .init_resource::<UiSignals>()
            .init_resource::<ShopUi>()
            .init_resource::<ShopOrigin>()
            .init_resource::<BuildMode>()
            .init_resource::<PurchaseFeedback>()
            .init_resource::<Jetpacks>()
            .init_resource::<Robots>()
            .init_resource::<Helpers>()
            .init_resource::<Buildings>()
            .init_resource::<Inventory>()
            .init_resource::<Ledger>();
        a.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        a.world_mut().resource_mut::<Ledger>().money = 10000.;
        a.add_observer(on_activate);
        a.add_systems(Update, (toggle_shop, choose_tool, controller_tab).chain());
        let pad = f::connect(&mut a);
        f::button(&mut a, pad, PadControl::Right, 1.);
        assert_eq!(*a.world().resource::<InputMode>(), InputMode::Shop);
        f::button(&mut a, pad, PadControl::Right, 0.);
        a.update();
        let (row, index) = a
            .world_mut()
            .run_system_once(|stock: Stock| {
                stock
                    .rows(Tab::Werkzeuge)
                    .into_iter()
                    .find_map(|r| {
                        let index = r.entries.iter().position(|e| {
                            matches!(&e.click,Click::Buy(i) if i.key=="feuerstock")
                                && e.blocked.is_none()
                        })?;
                        Some((r, index))
                    })
                    .expect("real affordable tool row")
            })
            .unwrap();
        let w = a.world_mut();
        let parent = w.spawn(TabGroup::modal()).id();
        let label = w.spawn_empty().id();
        let button = w
            .spawn((
                ShopButton::Entry(0, index),
                WidgetButton,
                TabIndex(0),
                InheritedVisibility::VISIBLE,
            ))
            .id();
        w.entity_mut(parent).add_child(button);
        w.resource_mut::<ShopUi>().rows.push(RowView {
            row,
            title: label,
            detail: None,
            labels: vec![],
            quotes: vec![],
            preview: None,
        });
        w.resource_mut::<InputFocus>()
            .set(button, FocusCause::Navigated);
        f::button(&mut a, pad, PadControl::South, 1.);
        let actions = f::actions(&mut a);
        assert_eq!(actions.len(), 1);
        assert!(
            matches!(&actions[0],ActionKind::Buy{item,..} if item.category==Category::Werkzeug && item.key=="feuerstock")
        );
        assert!(a.world().resource::<ShopUi>().pending.is_some());
        a.update(); // held button is not a new order
        assert!(f::actions(&mut a).is_empty());
        f::button(&mut a, pad, PadControl::South, 0.);
        f::button(&mut a, pad, PadControl::South, 1.); // pending purchase denies duplicate
        assert!(f::actions(&mut a).is_empty());
        f::button(&mut a, pad, PadControl::South, 0.);
        f::button(&mut a, pad, PadControl::East, 1.);
        assert_eq!(*a.world().resource::<InputMode>(), InputMode::Play);
        assert!(a.world().resource::<ShopUi>().pending.is_some());
    }

    #[test]
    fn same_workbench_and_mobile_purchase_state() {
        let mut mode = InputMode::Play;
        let mut origin = ShopOrigin::Mobile;
        assert!(open_workbench(&mut mode, &mut origin));
        assert_eq!(mode, InputMode::Shop);
        assert_eq!(origin, ShopOrigin::Workbench);
        assert!(!open_workbench(&mut mode, &mut origin));
        mode = InputMode::Map;
        assert!(!open_workbench(&mut mode, &mut origin));
    }
    #[test]
    fn freigeschaltetes_werkzeug_behaelt_denselben_widget_key() {
        let buy = Click::Buy(ItemKey {
            category: Category::Werkzeug,
            key: "feuerstock".into(),
        });
        let equip = Click::Equip("feuerstock".into());
        assert_eq!(entry_key(&buy), entry_key(&equip));
        assert_ne!(entry_key(&buy), entry_key(&Click::Equip("atem".into())));
    }
    #[test]
    fn e232_real_stock_quote_and_host_purchase_use_same_exact_boundaries() {
        use crate::vehicles::fleet::FleetPlugin;
        use bevy::ecs::system::RunSystemOnce;
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let radius = values.welt.radius_m as f64;
        let mut app = App::new();
        // Actual FleetPlugin and tool host systems; no renderer, no substituted
        // purchase routine. The supplied synthetic wallet values are per case.
        app.add_plugins(FleetPlugin)
            .insert_resource(PlanetGrid::new(radius, values.welt.hex_ziel_m2))
            .insert_resource(values)
            .init_resource::<Ledger>()
            .init_resource::<Inventory>()
            .init_resource::<Jetpacks>()
            .init_resource::<Players>()
            .insert_resource(LocalPlayer(PlayerId::HOST))
            .init_resource::<Robots>()
            .init_resource::<Helpers>()
            .init_resource::<Buildings>()
            .init_resource::<TickActions>()
            .init_resource::<Toasts>()
            .init_resource::<PurchaseFeedback>()
            .add_systems(FixedUpdate, apply_tool_actions.in_set(SimSet::Systems))
            .configure_sets(FixedUpdate, (SimSet::Movement, SimSet::Systems).chain());
        let world = app.world_mut();
        for (tab, item, price, cases) in [
            (
                Tab::Werkzeuge,
                ItemKey {
                    category: Category::Werkzeug,
                    key: "feuerstock".into(),
                },
                0.30,
                vec![
                    (0.30 - 2e-9, false),
                    (0.30 - 5e-10, true),
                    (0.30, true),
                    (0.30 + 2e-9, true),
                ],
            ),
            (
                Tab::Fahrzeuge,
                ItemKey {
                    category: Category::Fahrzeug,
                    key: "raumschiff".into(),
                },
                150000.,
                vec![
                    (149999.99995, false),
                    (150000. - 3e-7, false),
                    (150000. - 7.5e-8, true),
                    (150000., true),
                    (150000. + 3e-7, true),
                ],
            ),
        ] {
            assert_eq!(
                catalog::price(world.resource::<Balancing>(), &item),
                Some(price)
            );
            for (balance, covered) in cases {
                let mut ledger = Ledger::default();
                ledger.money = balance;
                world.insert_resource(ledger);
                world.insert_resource(Inventory {
                    tools: BTreeSet::from(["atem".into()]),
                });
                world.insert_resource(Fleet::default());
                world.insert_resource(PurchaseFeedback::default());
                let mut players = Players::default();
                players.join(
                    PlayerId::HOST,
                    PlayerPose {
                        pos: DVec3::Y * radius,
                        look: DVec3::X,
                    },
                );
                world.insert_resource(players);
                let current_item = item.clone();
                let (entry, quote, text) = world
                    .run_system_once(move |stock: Stock| {
                        let entry = stock
                            .rows(tab)
                            .into_iter()
                            .flat_map(|row| row.entries)
                            .find(|e| e.click == Click::Buy(current_item.clone()))
                            .expect("real catalog buy entry");
                        let quote = stock.quote(&entry.click).expect("real quote");
                        let text = quote_text(Some(quote), &entry, false);
                        (entry, quote, text)
                    })
                    .unwrap();
                assert_eq!(
                    entry.blocked.is_none(),
                    covered,
                    "{} balance={balance:.12}",
                    item.key
                );
                assert_eq!(quote.missing == 0.0, covered, "{text}");
                assert_eq!(text.contains("gedeckt"), covered, "{text}");
                assert_eq!(text.contains("Fehlen"), !covered, "{text}");
                if !covered && price - balance < 0.0001 {
                    assert!(text.contains("Fehlen < 0,0001"), "{text}");
                }
                let action = Action {
                    player: PlayerId::HOST,
                    seq: 1,
                    kind: ActionKind::Buy {
                        item: item.clone(),
                        at: DVec3::Y * radius,
                    },
                };
                world.resource_mut::<TickActions>().0 = vec![action.clone()];
                world.run_schedule(FixedUpdate);
                let owned = match item.category {
                    Category::Werkzeug => {
                        usize::from(world.resource::<Inventory>().tools.contains(&item.key))
                    }
                    Category::Fahrzeug => world
                        .resource::<Fleet>()
                        .all
                        .values()
                        .filter(|v| v.kind.key() == item.key)
                        .count(),
                    _ => unreachable!(),
                };
                assert_eq!(
                    owned,
                    usize::from(covered),
                    "actual host purchase: {} balance={balance:.12}",
                    item.key
                );
                assert_eq!(
                    world.resource::<PurchaseFeedback>().0[&PlayerId::HOST]
                        .reason
                        .is_none(),
                    covered
                );
                let expected = if covered {
                    (balance - price).max(0.)
                } else {
                    balance
                };
                assert_eq!(world.resource::<Ledger>().money, expected);
                world.resource_mut::<TickActions>().0 = vec![action];
                world.run_schedule(FixedUpdate);
                assert_eq!(
                    world.resource::<Ledger>().money,
                    expected,
                    "no replay debit"
                );
                if item.category == Category::Fahrzeug {
                    assert_eq!(world.resource::<Fleet>().all.len(), usize::from(covered));
                }
            }
        }
        // Impossible replicated/account state may not enable a button or
        // advertise covered funds. Catalog prices themselves stay unchanged.
        for balance in [f64::NAN, f64::INFINITY, -1.0] {
            world.resource_mut::<Ledger>().money = balance;
            let (blocked, no_quote) = world
                .run_system_once(|stock: Stock| {
                    let item = ItemKey {
                        category: Category::Werkzeug,
                        key: "feuerstock".into(),
                    };
                    // The preceding loop may have left owned equipment; evaluate
                    // the same real comparator and numerical quote by item key.
                    (
                        stock.unaffordable(0.30).is_some(),
                        stock.quote(&Click::Buy(item)).is_none(),
                    )
                })
                .unwrap();
            assert!(blocked && no_quote);
        }
    }

    #[test]
    fn fehlbetrag_aus_quote_und_pipeline_kein_falscher_gesamtpreis() {
        let buy = Entry {
            label: "Kaufen".into(),
            click: Click::Buy(ItemKey {
                category: Category::Werkzeug,
                key: "feuerstock".into(),
            }),
            blocked: Some("Dafür reicht das Geld nicht."),
        };
        let text = quote_text(Some(Quote::new(0.30, 0.12, 2., false)), &buy, false);
        assert!(
            text.contains("Preis 0,30") && text.contains("Fehlen 0,18") && text.contains("0,09 m²")
        );
        let line = Entry {
            label: "Bauen".into(),
            click: Click::Build(BuildMode::Pipeline),
            blocked: None,
        };
        assert!(
            quote_text(Some(Quote::new(2., 5., 1., true)), &line, false)
                .contains("Endpreis am Bauort")
        );
    }
}

#[cfg(test)]
mod purchase_identity_tests {
    use super::*;
    use crate::{
        automation::robots::RobotsPlugin,
        game::home_base::HomeBase,
        planet::ice::IceWorld,
        session::{
            Inbox, NextSeq, Replication, TickHits, TickThaw, TickVolume, ToHost, begin_tick,
            discard_stale_purchase_transmissions,
        },
        tools::thermal,
    };
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    fn item() -> ItemKey {
        ItemKey {
            category: Category::Roboter,
            key: "kleiner_roboter".into(),
        }
    }
    fn local_world(role: Role, player: PlayerId, epoch: u64) -> App {
        let mut a = App::new();
        a.insert_resource(role)
            .insert_resource(LocalPlayer(player))
            .insert_resource(SnapshotEpoch(epoch))
            .init_resource::<NextSeq>()
            .init_resource::<Outbox>()
            .init_resource::<Inbox>()
            .init_resource::<ToHost>()
            .init_resource::<TickActions>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<TickVolume>()
            .init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<ShopUi>()
            .init_resource::<UiSignals>()
            .init_resource::<IconMotionCues>()
            .init_resource::<Toasts>()
            .insert_resource(NetStatus::Connected)
            .insert_resource(InputMode::Shop)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<BuildMode>()
            .init_resource::<Inventory>()
            .init_resource::<Jetpacks>()
            .init_resource::<Helpers>()
            .replicate::<Ledger>("konto")
            .replicate::<Fleet>("flotte")
            .replicate::<Buildings>("bauten")
            .replicate_transient::<PurchaseFeedback>("kauf_resultat")
            .add_observer(on_activate);
        if role == Role::Host {
            a.add_plugins(RobotsPlugin);
        } else {
            a.replicate::<Robots>("roboter");
        }
        a
    }
    fn fixture(role: Role, local: PlayerId, volume: bool) -> App {
        let mut a = local_world(role, local, 7);
        let b = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let base = HomeBase::preview(&grid, &b.homebase);
        let ice = if volume {
            thermal::fixture_volume_ice(&b, &grid)
        } else {
            IceWorld::new(&grid, b.welt.abschluss_prozent)
        };
        let dir = if volume {
            thermal::fixture_work_direction(&ice, &grid, 26.)
        } else {
            -base.anchor
        };
        let pose = PlayerPose {
            pos: dir * grid.radius(),
            look: dir.any_orthonormal_vector(),
        };
        let mut players = Players::default();
        if role == Role::Host {
            players.join(
                PlayerId::HOST,
                PlayerPose {
                    pos: -pose.pos,
                    look: pose.look,
                },
            );
            // Exactly the same guest position as the local catalogue fixture.
            players.join(PlayerId::GUEST, pose);
        } else {
            players.join(local, pose);
        }
        a.insert_resource(b)
            .insert_resource(grid)
            .insert_resource(base)
            .insert_resource(ice)
            .insert_resource(players);
        // Isolated affordability fixture; not a claim about natural earned funds.
        a.world_mut().resource_mut::<Ledger>().money = 1_000_000.;
        a
    }
    fn activate(w: &mut World, button: ShopButton) {
        let entity = w.spawn(button).id();
        w.trigger(Activate { entity });
        w.despawn(entity);
    }
    fn buy_click(w: &mut World) -> LocalPurchaseToken {
        let row = w
            .run_system_once(|stock: Stock| {
                stock
                    .rows(Tab::Automatisierung)
                    .into_iter()
                    .find(|r| r.entries.iter().any(|e| e.click == Click::Buy(item())))
                    .expect("real repeatable catalogue item")
            })
            .unwrap();
        let index = row
            .entries
            .iter()
            .position(|e| e.click == Click::Buy(item()))
            .unwrap();
        assert!(row.entries[index].blocked.is_none());
        let title = w.spawn_empty().id();
        w.resource_mut::<ShopUi>().rows = vec![RowView {
            row,
            title,
            detail: None,
            labels: vec![],
            quotes: vec![],
            preview: None,
        }];
        activate(w, ShopButton::Entry(0, index));
        w.resource::<ShopUi>()
            .pending
            .as_ref()
            .expect("actual Activate creates tracked pending")
            .token
    }
    fn send(w: &mut World) -> Vec<Action> {
        w.run_system_once(begin_tick).unwrap();
        std::mem::take(&mut w.resource_mut::<ToHost>().0)
    }
    fn receive(host: &mut World, actions: Vec<Action>) {
        host.resource_mut::<Inbox>().0.extend(actions);
        host.run_schedule(FixedUpdate);
    }
    fn status(w: &mut World) {
        w.run_system_once(purchase_status).unwrap();
    }
    fn feedback_of(w: &World) -> Vec<StateBlob> {
        Replication::encode_all(w)
            .into_iter()
            .filter(|b| b.key == "kauf_resultat")
            .collect()
    }
    fn next_time(w: &mut World) {
        w.resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(5));
    }
    fn clear_signals(w: &mut World) {
        w.resource_mut::<UiSignals>().0.clear();
    }
    fn actual_purchase(actions: &[Action]) -> Action {
        actions
            .iter()
            .find(|a| matches!(a.kind, ActionKind::Buy { .. }))
            .unwrap()
            .clone()
    }

    /// Build the actual production catalogue, not a handcrafted RowView.
    /// AssetServer/ImageLoader is CPU-only here (no window/render device).
    fn actual_shop_fixture() -> App {
        use bevy::{
            app::TaskPoolPlugin,
            asset::{AssetMetaCheck, AssetPlugin},
            image::{CompressedImageFormats, ImageLoader},
        };
        let mut a = fixture(Role::Guest, PlayerId::GUEST, false);
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        a.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: assets.to_string_lossy().into_owned(),
                watch_for_changes_override: Some(false),
                use_asset_processor_override: Some(false),
                meta_check: AssetMetaCheck::Never,
                ..default()
            },
        ))
        .init_asset::<Image>()
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_resource::<ShopArt>()
        .init_resource::<ShopOrigin>()
        .init_resource::<InputFocus>()
        .replicate::<Inventory>("bestand");
        a.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert(START_TOOL.into());
        a.world_mut().run_system_once(load_shop_art).unwrap();
        a
    }
    fn render_actual_shop(w: &mut World) {
        // The production UI systems in their actual order. Explicit refresh
        // avoids dependency on elapsed wall time in this CPU regression.
        w.resource_mut::<ShopUi>().next_refresh = 0.;
        w.run_system_once(sync_panel).unwrap();
        w.run_system_once(purchase_status).unwrap();
        w.run_system_once(refresh_panel).unwrap();
        w.run_system_once(style_buttons).unwrap();
        w.run_system_once(paint_shop_book).unwrap();
        w.run_system_once(paint_shop_buttons).unwrap();
        w.run_system_once(paint_shop_focus).unwrap();
    }
    fn real_widget(w: &mut World, wanted: &str) -> Entity {
        w.query::<(Entity, &WidgetKey)>()
            .iter(w)
            .find_map(|(entity, key)| (key.0 == wanted).then_some(entity))
            .expect("actual instantiated catalogue button")
    }
    fn actual_quote(w: &World, wanted: &str) -> Entity {
        w.resource::<ShopUi>()
            .rows
            .iter()
            .find_map(|row| {
                row.row
                    .entries
                    .iter()
                    .zip(&row.quotes)
                    .find_map(|(entry, entity)| {
                        (entry_key(&entry.click) == wanted).then_some(*entity)
                    })
            })
            .expect("actual catalogue quote text")
    }
    fn assert_picture(w: &World, entity: Entity, picture: ShopPicture) {
        assert_eq!(
            w.get::<ImageNode>(entity).unwrap().image,
            w.resource::<ShopArt>().handle(picture)
        );
    }
    fn apply_shop_replica(source: &World, target: &mut World, keys: &[&str]) {
        let blobs: Vec<_> = Replication::encode_all(source)
            .into_iter()
            .filter(|blob| keys.contains(&blob.key.as_str()))
            .collect();
        assert_eq!(blobs.len(), keys.len());
        Replication::apply(target, &blobs).unwrap();
    }

    #[test]
    fn e120_distinct_client_locales_share_one_authoritative_purchase() {
        let mut guest = actual_shop_fixture();
        let mut host = fixture(Role::Host, PlayerId::HOST, false);
        host.replicate::<Inventory>("bestand");
        host.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert(START_TOOL.into());
        host.world_mut().insert_resource(Preferences::default());
        let mut english = Preferences::default();
        english.language = LocalLanguage::En;
        guest.world_mut().insert_resource(english);
        let budget = host.world().resource::<Ledger>().money;
        let price = host.world().resource::<Balancing>().werkzeuge["feuerstock"].preis;
        apply_shop_replica(host.world(), guest.world_mut(), &["konto", "bestand"]);
        // Both views read exactly the same item key and authoritative affordability.
        let de = host
            .world_mut()
            .run_system_once(|stock: Stock| stock.tools())
            .unwrap();
        let en = guest
            .world_mut()
            .run_system_once(|stock: Stock| stock.tools())
            .unwrap();
        let key = "shop:tool:feuerstock";
        let de = de
            .iter()
            .find(|r| r.entries.iter().any(|e| entry_key(&e.click) == key))
            .unwrap();
        let en = en
            .iter()
            .find(|r| r.entries.iter().any(|e| entry_key(&e.click) == key))
            .unwrap();
        assert_eq!(de.title, "Feuerstein und Stahl");
        assert_eq!(en.title, "Flint and steel");
        assert_eq!(de.entries[0].click, en.entries[0].click);
        assert!(de.entries[0].blocked.is_none() && en.entries[0].blocked.is_none());
        let w = guest.world_mut();
        render_actual_shop(w);
        assert!(
            w.query::<&Text>()
                .iter(w)
                .any(|t| t.0 == "MISSION / MOBILE CATALOGUE")
        );
        let quote = actual_quote(w, key);
        assert!(w.get::<Text>(quote).unwrap().0.contains("covered"));
        let button = real_widget(w, key);
        w.trigger(Activate { entity: button });
        let order = actual_purchase(&send(w));
        let ActionKind::Buy { item, .. } = &order.kind else {
            panic!("real buy")
        };
        assert_eq!(&item.key, "feuerstock");
        // Even while in-flight, language is only presentation. After rebuilding
        // controls, no new action is enqueued and the exact correlation survives.
        let token = w.resource::<ShopUi>().pending.as_ref().unwrap().token;
        w.resource_mut::<Preferences>().language = LocalLanguage::De;
        render_actual_shop(w);
        render_actual_shop(w);
        assert!(
            w.query::<&Text>()
                .iter(w)
                .any(|t| t.0 == "MISSION / MOBILER KATALOG")
        );
        assert_eq!(
            w.resource::<ShopUi>().pending.as_ref().unwrap().token,
            token
        );
        let h = host.world_mut();
        h.resource_mut::<TickActions>().0 = vec![order.clone()];
        h.run_system_once(apply_tool_actions).unwrap();
        assert_eq!(h.resource::<Ledger>().money, budget - price);
        // Replay same action: host sees one purchase only.
        h.run_system_once(apply_tool_actions).unwrap();
        assert_eq!(h.resource::<Ledger>().money, budget - price);
        apply_shop_replica(
            host.world(),
            guest.world_mut(),
            &["konto", "bestand", "kauf_resultat"],
        );
        let w = guest.world_mut();
        render_actual_shop(w);
        assert!(w.resource::<ShopUi>().pending.is_none());
        assert_eq!(w.resource::<Ledger>().money, budget - price);
        assert!(w.resource::<Inventory>().tools.contains("feuerstock"));
        assert_eq!(w.resource::<Preferences>().language, LocalLanguage::De);
        // A genuine confirmed receipt stays canonical and renders in whichever
        // language this same guest picks next. No new transaction, no debit.
        let canonical=w.resource::<ShopUi>().message.clone();
        assert_eq!(canonical,"Bestätigt: Feuerstein und Stahl");
        w.resource_mut::<Preferences>().language=LocalLanguage::En;
        // The real sync_panel despawns the old-language panel this update;
        // on the next update it mounts the replacement, preserving receipt.
        render_actual_shop(w);
        assert!(w.resource::<ShopUi>().panel.is_none());
        render_actual_shop(w);
        let panel=w.resource::<ShopUi>().panel.unwrap();
        assert_eq!(w.get::<Text>(panel.message).unwrap().0,"Confirmed: Flint and steel");
        assert_eq!(w.resource::<ShopUi>().message,canonical);
        assert!(w.resource::<ShopUi>().pending.is_none());
        assert_eq!(w.resource::<Ledger>().money,budget-price);
        w.resource_mut::<Preferences>().language=LocalLanguage::De;
        // The real sync_panel despawns the old-language panel this update;
        // on the next update it mounts the replacement, preserving receipt.
        render_actual_shop(w);
        assert!(w.resource::<ShopUi>().panel.is_none());
        render_actual_shop(w);
        let panel=w.resource::<ShopUi>().panel.unwrap();
        assert_eq!(w.get::<Text>(panel.message).unwrap().0,canonical);
        assert_eq!(host.world().resource::<Preferences>().language,LocalLanguage::De);
    }

    #[test]
    fn e120_actual_assignment_and_rejection_display_keep_owned_entity_ids() {
        let title=format!("{} 77",locale::equipment(LocalLanguage::De,"kleiner_roboter"));
        let assign=assigned(&title,true,HexId(9012));
        assert_eq!(locale::legacy_notice(LocalLanguage::En,&assign),"Small robot 77: Assignment for field 9012");
        assert_eq!(locale::legacy_notice(LocalLanguage::De,&assign),assign);
        let reject=format!("{title}: Kein freier, tragfähiger Roboter-Stellplatz in Reichweite. Geh ein Stück weiter.");
        assert_eq!(locale::legacy_notice(LocalLanguage::En,&reject),"Small robot 77: No free, stable parking spot for the robot in range. Move a little farther.");
        assert_eq!(locale::legacy_notice(LocalLanguage::En,&assigned(&title,false,HexId(9012))),"Small robot 77: recalled");
    }

    #[test]
    fn e191_cozy_real_catalogue_buttons_money_receipt_recovery_and_both_origins() {
        use crate::menu::illustration::IndustrialIcon;
        let mut guest = actual_shop_fixture();
        let mut host = fixture(Role::Host, PlayerId::HOST, false);
        host.replicate::<Inventory>("bestand");
        host.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert(START_TOOL.into());
        // A genuine low-balance UI snapshot, then a confirmed host balance.
        // Fixture balances only; no real user profile/infinite money mode.
        guest.world_mut().resource_mut::<Ledger>().money = 0.;
        render_actual_shop(guest.world_mut());
        let w = guest.world_mut();
        let panel = w.resource::<ShopUi>().panel.unwrap();
        let book = w
            .query_filtered::<Entity, With<ShopBook>>()
            .single(w)
            .unwrap();
        assert_eq!(w.get::<ChildOf>(book).unwrap().parent(), panel.root);
        assert!(w.get::<ShellPanel>(book).is_some());
        assert_eq!(w.get::<Node>(book).unwrap().max_width, px(1080.));
        assert_eq!(w.get::<Node>(book).unwrap().height, px(680.));
        assert!(matches!(
            &w.get::<ImageNode>(book).unwrap().image_mode,
            NodeImageMode::Sliced(_)
        ));
        assert!(w.get::<ScrollArea>(panel.list).is_some());
        assert_eq!(w.get::<ChildOf>(panel.list).unwrap().parent(), book);
        assert_eq!(w.get::<ChildOf>(panel.message).unwrap().parent(), book);
        assert_eq!(w.get::<ChildOf>(panel.recovery).unwrap().parent(), book);
        assert_eq!(
            w.get::<Node>(panel.recovery).unwrap().display,
            Display::None
        );
        assert!(
            w.query::<&Text>()
                .iter(w)
                .any(|text| text.0 == "MISSION / MOBILER KATALOG")
        );
        assert!(
            w.query::<&Text>()
                .iter(w)
                .any(|text| text.0 == "Ausrüstung")
        );
        for (tab, _) in TABS {
            let entity = real_widget(w, &format!("shop:{:?}", ShopButton::Tab(tab)));
            assert!(w.get::<WidgetButton>(entity).is_some());
            assert!(
                w.get::<StyledButton>(entity).is_some(),
                "keep real E148 motion anchor"
            );
            assert!(w.get::<TabIndex>(entity).is_some());
        }
        let selected = real_widget(w, "shop:Tab(Werkzeuge)");
        assert_picture(w, selected, ShopPicture::Primary);
        let mut square = w
            .query_filtered::<(&Node, &Pickable), (With<IconMotionAnchor>, With<IndustrialIcon>)>();
        let previews = square.iter(w).count();
        assert!(previews >= 14, "real 14 tool portraits");
        for (node, pick) in square.iter(w) {
            assert_eq!(node.width, px(EQUIPMENT_PX));
            assert_eq!(node.height, px(EQUIPMENT_PX));
            assert_eq!(*pick, Pickable::IGNORE);
        }
        let key = "shop:tool:feuerstock";
        let button = real_widget(w, key);
        let quote = actual_quote(w, key);
        assert!(w.get::<InteractionDisabled>(button).is_some());
        assert!(w.get::<TabIndex>(button).is_none());
        assert_picture(w, button, ShopPicture::Disabled);
        assert_eq!(w.get::<TextColor>(quote).unwrap().0, RUST);
        assert!(w.get::<Text>(quote).unwrap().0.contains("Fehlen"));
        w.trigger(Activate { entity: button });
        assert!(
            w.resource::<ShopUi>().pending.is_none(),
            "blocked native action must not purchase"
        );

        // Same widget AND real quote update after an authoritative balance
        // blob, not a skin-generated purchase/optimistic amount.
        let money = host.world().resource::<Ledger>().money;
        let price = host.world().resource::<Balancing>().werkzeuge["feuerstock"].preis;
        apply_shop_replica(host.world(), guest.world_mut(), &["konto"]);
        let w = guest.world_mut();
        render_actual_shop(w);
        assert_eq!(real_widget(w, key), button);
        assert_eq!(actual_quote(w, key), quote);
        assert!(w.get::<InteractionDisabled>(button).is_none());
        assert!(w.get::<TabIndex>(button).is_some());
        assert_picture(w, button, ShopPicture::Primary);
        assert!(w.get::<Text>(quote).unwrap().0.contains("gedeckt"));
        w.resource_mut::<InputFocus>()
            .set(button, FocusCause::Navigated);
        w.trigger(Activate { entity: button });
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Pending);
        let first = actual_purchase(&send(w));
        render_actual_shop(w);
        let ActionKind::Buy { item, .. } = &first.kind else {
            panic!("real buy")
        };
        assert_eq!(item.key, "feuerstock");
        assert_eq!(item.category, Category::Werkzeug);
        let h = host.world_mut();
        h.resource_mut::<TickActions>().0 = vec![first.clone()];
        h.run_system_once(apply_tool_actions).unwrap();
        assert_eq!(h.resource::<Ledger>().money, money - price);

        // A lost/delayed receipt must show Unknown and the *same* retry,
        // never imply rejection or create another debit through the skin.
        let w = guest.world_mut();
        next_time(w);
        render_actual_shop(w);
        let panel = w.resource::<ShopUi>().panel.unwrap();
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Unknown);
        assert_eq!(
            w.get::<Node>(panel.recovery).unwrap().display,
            Display::Flex
        );
        assert_eq!(w.get::<TextColor>(panel.message).unwrap().0, OCHRE);
        assert_ne!(
            notice_colors(ShopNotice::Unknown),
            notice_colors(ShopNotice::Error)
        );
        let retry = real_widget(w, "shop:RetryPurchase");
        let dismiss = real_widget(w, "shop:DismissPurchase");
        assert!(w.get::<InteractionDisabled>(retry).is_none());
        assert!(w.get::<InteractionDisabled>(dismiss).is_none());
        assert!(w.get::<InteractionDisabled>(button).is_some());
        w.trigger(Activate { entity: retry });
        let again = actual_purchase(&send(w));
        assert_eq!(again, first);
        let h = host.world_mut();
        h.resource_mut::<TickActions>().0 = vec![again];
        h.run_system_once(apply_tool_actions).unwrap();
        assert_eq!(h.resource::<Ledger>().money, money - price);

        apply_shop_replica(
            host.world(),
            guest.world_mut(),
            &["konto", "bestand", "kauf_resultat"],
        );
        let w = guest.world_mut();
        render_actual_shop(w);
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Confirmed);
        assert!(w.resource::<ShopUi>().pending.is_none());
        assert_eq!(w.resource::<Ledger>().money, money - price);
        let panel = w.resource::<ShopUi>().panel.unwrap();
        assert_eq!(
            w.get::<Node>(panel.recovery).unwrap().display,
            Display::None
        );
        assert_eq!(w.get::<TextColor>(panel.message).unwrap().0, SECONDARY_INK);
        assert_eq!(real_widget(w, key), button, "same Buy -> Equip widget");
        assert_picture(w, button, ShopPicture::Rest);
        assert!(w.get::<InteractionDisabled>(retry).is_some());

        // Both actual opening origins use the same unaltered state and
        // restore per-tab focus/scroll. Then inspect real model previews.
        w.get_mut::<ScrollPosition>(panel.list).unwrap().0.y = 88.;
        w.resource_mut::<InputFocus>()
            .set(button, FocusCause::Navigated);
        let close = real_widget(w, "shop:Close");
        w.trigger(Activate { entity: close });
        render_actual_shop(w);
        assert!(w.resource::<ShopUi>().panel.is_none());
        assert_eq!(*w.resource::<InputMode>(), InputMode::Play);
        let mut mode = *w.resource::<InputMode>();
        let mut origin = *w.resource::<ShopOrigin>();
        assert!(open_workbench(&mut mode, &mut origin));
        w.insert_resource(mode);
        w.insert_resource(origin);
        render_actual_shop(w);
        assert!(w.query::<&Text>().iter(w).any(|text| text.0 == "Werkbank"));
        assert!(
            w.query::<&Text>()
                .iter(w)
                .any(|text| text.0 == "STATION / WERKBANK")
        );
        let panel = w.resource::<ShopUi>().panel.unwrap();
        assert_eq!(w.get::<ScrollPosition>(panel.list).unwrap().0.y, 88.);
        let equipped = real_widget(w, key);
        assert_eq!(w.resource::<InputFocus>().get(), Some(equipped));

        let robots = real_widget(w, "shop:Tab(Automatisierung)");
        w.trigger(Activate { entity: robots });
        render_actual_shop(w);
        let mut models =
            w.query_filtered::<(&Node, &Pickable), (With<IconMotionAnchor>, Without<IndustrialIcon>)>();
        assert!(models.iter(w).count() >= 3);
        for (node, pick) in models.iter(w) {
            assert_eq!(node.width, px(MODEL_WIDTH_PX));
            assert_eq!(node.height, px(MODEL_HEIGHT_PX));
            assert!((MODEL_WIDTH_PX / MODEL_HEIGHT_PX - 260.0 / 188.0).abs() < 1e-6);
            assert_eq!(*pick, Pickable::IGNORE);
        }
    }

    #[test]
    fn e228_real_click_same_item_delayed_receipt_and_retry_book_exactly_once() {
        for volume in [false, true] {
            let mut guest = fixture(Role::Guest, PlayerId::GUEST, volume);
            let mut host = fixture(Role::Host, PlayerId::HOST, volume);
            host.add_systems(FixedUpdate, begin_tick.in_set(SimSet::Input))
                .configure_sets(
                    FixedUpdate,
                    (SimSet::Input, SimSet::Tools, SimSet::AfterThaw).chain(),
                );
            // Actual host placement systems, actual ledger and receipt. Every
            // guest request was generated from the real catalogue Activate.
            let money = host.world().resource::<Ledger>().money;
            let price = host
                .world()
                .resource::<Balancing>()
                .automatisierung
                .kleiner_roboter
                .preis;
            let w = guest.world_mut();
            w.resource_mut::<Outbox>()
                .push(ActionKind::JetpackHeld(false));
            let first_token = buy_click(w);
            w.resource_mut::<Outbox>()
                .push(ActionKind::JetpackHeld(true));
            w.resource_mut::<Outbox>()
                .push(ActionKind::SelectTool("atem".into()));
            assert!(
                w.resource::<Outbox>()
                    .purchase_action(first_token)
                    .is_none()
            );
            let actions = send(w);
            let first = actual_purchase(&actions);
            assert_eq!(actions.len(), 3);
            assert_eq!(actions[0].kind, ActionKind::JetpackHeld(true));
            assert_eq!(actions[1], first);
            assert_eq!(actions[2].kind, ActionKind::SelectTool("atem".into()));
            assert_eq!([actions[0].seq, actions[1].seq, actions[2].seq], [1, 2, 3]);
            assert_eq!(
                w.resource::<Outbox>().purchase_action(first_token),
                Some(&first)
            );
            receive(host.world_mut(), actions);
            assert_eq!(host.world().resource::<Robots>().all.len(), 1);
            assert_eq!(host.world().resource::<Ledger>().money, money - price);
            let delayed = feedback_of(host.world());
            assert_eq!(
                host.world().resource::<PurchaseFeedback>().0[&PlayerId::GUEST].seq,
                first.seq
            );
            assert!(
                host.world().resource::<PurchaseFeedback>().0[&PlayerId::GUEST]
                    .reason
                    .is_none()
            );

            // Host really bought the robot, but withhold its encoded receipt.
            clear_signals(w);
            next_time(w);
            status(w);
            assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Unknown);
            assert!(
                w.resource::<ShopUi>()
                    .message
                    .contains(&format!("#{}", first.seq))
            );
            assert!(w.resource::<UiSignals>().0.is_empty());
            assert!(w.resource::<ShopUi>().pending.as_ref().unwrap().can_retry);
            activate(w, ShopButton::RetryPurchase);
            activate(w, ShopButton::RetryPurchase); // same frame cannot enqueue twice
            w.resource_mut::<Outbox>()
                .push(ActionKind::JetpackHeld(false));
            let retry = send(w);
            assert_eq!(retry.len(), 2);
            assert_eq!(
                retry[0], first,
                "same player, seq, kind and exact desired position"
            );
            assert_eq!(retry[1].seq, 4, "retry consumes no new sequence");
            // Deliberately stronger than normal transport (which filters the
            // duplicate high-water mark): deliver it even to robot authority.
            receive(host.world_mut(), retry);
            assert_eq!(host.world().resource::<Ledger>().money, money - price);
            assert_eq!(host.world().resource::<Robots>().all.len(), 1);
            assert_eq!(feedback_of(host.world()), delayed);

            activate(w, ShopButton::DismissPurchase);
            assert!(w.resource::<ShopUi>().pending.is_none());
            assert!(
                w.resource::<ShopUi>()
                    .message
                    .contains("zusätzlicher neuer Auftrag")
            );
            let second_token = buy_click(w);
            assert_ne!(first_token, second_token);
            // No assignment yet; a delayed first success cannot confirm even
            // the same visible item. Nor can it after numbering the second.
            Replication::apply(w, &delayed).unwrap();
            clear_signals(w);
            status(w);
            assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Pending);
            assert!(w.resource::<UiSignals>().0.is_empty());
            let second_actions = send(w);
            let second = actual_purchase(&second_actions);
            assert_eq!(second.kind, first.kind);
            assert_eq!(second.seq, 5);
            status(w);
            assert!(w.resource::<ShopUi>().pending.is_some());
            assert!(w.resource::<UiSignals>().0.is_empty());
            receive(host.world_mut(), second_actions);
            assert_eq!(host.world().resource::<Ledger>().money, money - 2. * price);
            assert_eq!(host.world().resource::<Robots>().all.len(), 2);
            let robots = host.world().resource::<Robots>();
            assert_ne!(robots.all[&RobotId(0)].pos, robots.all[&RobotId(1)].pos);
            Replication::apply(w, &Replication::encode_all(host.world())).unwrap();
            status(w);
            assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Confirmed);
            assert!(w.resource::<ShopUi>().pending.is_none());
            assert_eq!(w.resource::<UiSignals>().0, vec![UiSignal::Purchase]);
            status(w);
            assert_eq!(w.resource::<UiSignals>().0, vec![UiSignal::Purchase]);
            assert!(
                Replication::encode_persistent(w)
                    .iter()
                    .all(|b| b.key != "kauf_resultat")
            );
        }
    }

    #[test]
    fn e228_snapshot_between_input_output_discards_only_stale_purchase_and_never_replays() {
        let mut a = fixture(Role::Guest, PlayerId::GUEST, false);
        let w = a.world_mut();
        let old_token = buy_click(w);
        w.resource_mut::<Outbox>()
            .push(ActionKind::SelectTool("atem".into()));
        w.run_system_once(begin_tick).unwrap();
        let old = w
            .resource::<Outbox>()
            .purchase_action(old_token)
            .unwrap()
            .clone();
        assert_eq!(w.resource::<ToHost>().0.len(), 2);
        // Real schedules allow snapshot receive between Input and Output.
        w.resource_mut::<SnapshotEpoch>().0 += 1;
        w.run_system_once(discard_stale_purchase_transmissions)
            .unwrap();
        assert!(!w.resource::<Outbox>().knows_purchase(old_token));
        let remaining = &w.resource::<ToHost>().0;
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].kind, ActionKind::SelectTool("atem".into()));
        clear_signals(w);
        status(w);
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Unknown);
        assert!(!w.resource::<ShopUi>().pending.as_ref().unwrap().can_retry);
        activate(w, ShopButton::RetryPurchase);
        assert!(w.resource::<Outbox>().purchase_action(old_token).is_none());
        // An old matching numeric sequence after snapshot cannot resolve old UI.
        w.resource_mut::<PurchaseFeedback>()
            .record(&old, &Ok::<(), &str>(()));
        status(w);
        assert!(w.resource::<ShopUi>().pending.is_some());
        assert!(w.resource::<UiSignals>().0.is_empty());
        activate(w, ShopButton::DismissPurchase);
        w.insert_resource(NextSeq::default());
        w.insert_resource(Outbox::default());
        w.insert_resource(ToHost::default());
        let new_token = buy_click(w);
        assert_ne!(new_token, old_token);
        let new = actual_purchase(&send(w));
        assert_eq!(new.seq, old.seq, "sequence can restart after rejoin");
        clear_signals(w);
        status(w);
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Pending);
        assert!(w.resource::<UiSignals>().0.is_empty());
        // The pre-existing same-number receipt does not prove a new purchase.
        next_time(w);
        status(w);
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Unknown);
        assert!(!w.resource::<ShopUi>().pending.as_ref().unwrap().can_retry);
    }

    #[test]
    fn e228_local_authority_exact_rejection_and_no_retry_or_unnumbered_send() {
        for role in [Role::Solo, Role::Host] {
            let mut a = fixture(role, PlayerId::HOST, false);
            let w = a.world_mut();
            let token = buy_click(w);
            next_time(w);
            clear_signals(w);
            status(w);
            assert!(
                w.resource::<ShopUi>()
                    .message
                    .contains("noch nicht nummeriert")
            );
            assert!(w.resource::<UiSignals>().0.is_empty());
            w.run_system_once(begin_tick).unwrap();
            let action = actual_purchase(&w.resource::<TickActions>().0);
            status(w);
            assert!(
                w.resource::<ShopUi>()
                    .message
                    .contains(&format!("#{}", action.seq))
            );
            assert_eq!(w.resource::<Outbox>().purchase_action(token), Some(&action));
            assert!(!w.resource::<ShopUi>().pending.as_ref().unwrap().can_retry);
            activate(w, ShopButton::RetryPurchase);
            w.run_system_once(begin_tick).unwrap();
            assert!(w.resource::<TickActions>().0.is_empty());
            // Only a matching host receipt is a rejection, not a local timeout.
            w.resource_mut::<PurchaseFeedback>()
                .record(&action, &Err::<(), _>("Host rejected"));
            status(w);
            assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Error);
            assert_eq!(w.resource::<UiSignals>().0, vec![UiSignal::Reject]);
            assert!(w.resource::<Outbox>().purchase_action(token).is_none());
        }
        let mut a = fixture(Role::Guest, PlayerId::GUEST, false);
        let w = a.world_mut();
        buy_click(w);
        w.insert_resource(NetStatus::Lost("test disconnect".into()));
        status(w);
        assert!(send(w).is_empty());
        assert_eq!(w.resource::<ShopUi>().message_kind, ShopNotice::Unknown);
        assert!(!w.resource::<ShopUi>().pending.as_ref().unwrap().can_retry);
    }
}
