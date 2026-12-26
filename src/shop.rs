//! Textshop, Freischaltungen und Werkzeugwahl.
//!
//! Der Host verarbeitet hier nur Handwerkzeuge und deren Auswahl. Fahrzeuge,
//! Roboter, Helfer und Bauten bucht der jeweilige Fachbereich; das Fenster
//! schickt dafür nur die Action.

use bevy::{
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    math::DVec3,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button as WidgetButton, ScrollArea},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    automation::{drivers::Helpers, robots::Robots},
    balancing::{Balancing, ToolSettings, catalog},
    economy::ledger::Ledger,
    input::{CameraMode, InputMode, Toasts},
    menu::{
        shop::missing_area,
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    palette,
    planet::grid::PlanetGrid,
    player::jetpack::{self, Jetpacks},
    session::{
        GameState, LocalPlayer, Outbox, Players, ReplicateAppExt, RoundSetup, SimSet, TickActions,
        types::*,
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
            .init_resource::<ShopFont>()
            .add_systems(Startup, load_font)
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
                    refresh_panel,
                    style_buttons,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), leave_round)
            .add_observer(on_activate);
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
) {
    for action in &actions.0 {
        if !players.get(action.player).is_some_and(|p| p.connected) {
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
            ActionKind::SelectTool(key) if inventory.tools.contains(key) => key,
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

/// B öffnet und schließt, Escape schließt. Escape wird verbraucht, damit das
/// Pausenmenü nicht im selben Bild aufgeht.
fn toggle_shop(mut keys: ResMut<ButtonInput<KeyCode>>, mut mode: ResMut<InputMode>) {
    match *mode {
        InputMode::Play if keys.just_pressed(KeyCode::KeyB) => *mode = InputMode::Shop,
        InputMode::Shop
            if keys.just_pressed(KeyCode::KeyB) || keys.just_pressed(KeyCode::Escape) =>
        {
            keys.clear_just_pressed(KeyCode::Escape);
            *mode = InputMode::Play;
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
    let steps = scrolled.trunc();
    *scrolled -= steps;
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
    mut known: Local<BTreeSet<String>>,
    mut toasts: ResMut<Toasts>,
) {
    if !inventory.is_changed() {
        return;
    }
    let new: Vec<_> = inventory.tools.difference(&known).cloned().collect();
    // Mehrere auf einmal sind ein übernommener Spielstand, kein Kauf.
    if let [key] = &new[..]
        && key != START_TOOL
    {
        toasts.0.push(format!(
            "Neu für euch beide: {}",
            catalog::display_name(key)
        ));
    }
    *known = inventory.tools.clone();
}

fn leave_round(mut mode: ResMut<InputMode>, mut ui: ResMut<ShopUi>) {
    if *mode == InputMode::Shop {
        *mode = InputMode::Play;
    }
    // Das Fenster selbst entfernt `DespawnOnExit`.
    *ui = ShopUi::default();
}

// ---------------------------------------------------------------- Inhalt

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Werkzeuge,
    Fahrzeuge,
    Versorgung,
    Automatisierung,
}

const TABS: [(Tab, &str); 4] = [
    (Tab::Werkzeuge, "Werkzeuge"),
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
        self.is_heading() == other.is_heading() && self.entries.len() == other.entries.len()
    }
}

/// Alles, was die Liste anzeigt.
#[derive(bevy::ecs::system::SystemParam)]
struct Stock<'w> {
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
}

impl Stock<'_> {
    /// Kleine Toleranz: Der Kontostand ist eine Summe vieler Bruchteile.
    fn unaffordable(&self, price: f64) -> Option<&'static str> {
        (self.ledger.money + price.abs() * 1e-9 < price).then_some("Dafür reicht das Geld nicht.")
    }

    fn rows(&self, tab: Tab) -> Vec<Row> {
        match tab {
            Tab::Werkzeuge => self.tools(),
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
                Category::Ausruestung => {
                    usize::from(item.key == jetpack::KEY && self.jetpacks.unlocked)
                }
            }),
            Click::Upgrade(id, path) => self.fleet.all.get(id).map(|v| match path {
                UpgradePath::Breite => v.breite_stufe as usize,
                UpgradePath::Tempo => v.tempo_stufe as usize,
            }),
            _ => None,
        }
    }

    fn tools(&self) -> Vec<Row> {
        let equipped = self
            .players
            .get(self.local.0)
            .map_or("", |p| p.tool.as_str());
        let mut rows = vec![Row::heading(
            "Einmal kaufen, beide dürfen es benutzen. Wechseln mit Mausrad oder 1–9.",
        )];
        let jetpack = &self.values.jetpack;
        rows.push(Row {
            title: "Jetpack · Teamausrüstung".into(),
            detail: format!(
                "{} s eigene Schubreserve je Spieler · regeneriert am Boden · nach erster Werkzeugfreischaltung · Leertaste halten",
                number(jetpack.reserve_s),
            ),
            entries: vec![Entry {
                label: if self.jetpacks.unlocked { "Team freigeschaltet".into() } else { format!("Kaufen · {}", money(jetpack.preis)) },
                blocked: if self.jetpacks.unlocked { Some("Bereits für beide freigeschaltet.") }
                    else if !jetpack::can_unlock(&self.inventory) { Some("Erst ein anderes Werkzeug als Atem freischalten.") }
                    else { self.unaffordable(jetpack.preis) },
                click: Click::Buy(ItemKey {category:Category::Ausruestung,key:jetpack::KEY.into()}),
            }],
        });
        rows.push(Row::heading("Handwerkzeuge"));
        for item in catalog::items(&self.values, Category::Werkzeug) {
            let Some(settings) = self.values.werkzeuge.get(&item.key) else {
                continue;
            };
            let owned = self.inventory.tools.contains(&item.key);
            let entry = if owned {
                let active = item.key == equipped;
                Entry {
                    label: if active { "Ausgerüstet" } else { "Ausrüsten" }.into(),
                    blocked: active.then_some("Das hältst du schon in der Hand."),
                    click: Click::Equip(item.key.clone()),
                }
            } else {
                let Some(price) = catalog::price(&self.values, &item) else {
                    continue;
                };
                Entry {
                    label: format!("Kaufen · {}", money(price)),
                    blocked: self.unaffordable(price),
                    click: Click::Buy(item.clone()),
                }
            };
            let current_rate = self
                .values
                .werkzeuge
                .get(equipped)
                .map_or(0., |tool| tool_rate(&self.values, tool));
            let rate = tool_rate(&self.values, settings);
            let comparison = if current_rate > 0. {
                format!(" · {:.1}× ausgerüstetes Werkzeug", rate / current_rate)
            } else {
                String::new()
            };
            let missing = if owned {
                String::new()
            } else {
                let price = catalog::price(&self.values, &item).unwrap_or_default();
                if let Some(area) =
                    missing_area(price, self.ledger.money, self.values.wirtschaft.geld_pro_m2)
                {
                    format!(
                        " · fehlen {} Geld / {:.3} m² neues Eis",
                        money((price - self.ledger.money).max(0.)),
                        area
                    )
                } else {
                    format!(
                        " · fehlen {} Geld",
                        money((price - self.ledger.money).max(0.))
                    )
                }
            };
            rows.push(Row {
                title: catalog::display_name(&item.key),
                detail: format!(
                    "{} m²/s · Reichweite {} m · {}{comparison}{missing}",
                    number(tool_rate(&self.values, settings)),
                    number(settings.reichweite_m),
                    if owned {
                        "freigeschaltet"
                    } else {
                        "einmalige Freischaltung"
                    }
                ),
                entries: vec![entry],
            });
        }
        rows
    }

    /// Mehrfach kaufbarer Artikel.
    fn repeatable(&self, item: ItemKey, stats: String, owned: usize) -> Option<Row> {
        let price = catalog::price(&self.values, &item)?;
        Some(Row {
            title: catalog::display_name(&item.key),
            detail: format!("{stats} · mehrfach kaufbar · vorhanden: {owned}"),
            entries: vec![Entry {
                label: format!("Kaufen · {}", money(price)),
                blocked: self.unaffordable(price),
                click: Click::Buy(item),
            }],
        })
    }

    fn vehicles(&self) -> Vec<Row> {
        let mut rows = vec![Row::heading("Neue Fahrzeuge stehen gleich vor dir.")];
        for item in catalog::items(&self.values, Category::Fahrzeug) {
            let Some(s) = self.values.fahrzeuge.get(&item.key) else {
                continue;
            };
            let mut stats = drive_stats(s.breite_m[0], s.tempo_m_pro_s[0]);
            if let Some(liters) = s.tank_l {
                stats += &format!(" · Tank {} l", number(liters));
            }
            if let Some(kwh) = s.akku_kwh {
                stats += &format!(" · Akku {} kWh", number(kwh));
            }
            if let Some(speed) = s.flugtempo_m_pro_s {
                stats += &format!(" · Flug {} m/s", number(speed));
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
            rows.push(Row::heading("Eure Flotte · jede Ausbaustufe einmalig"));
        }
        for vehicle in self.fleet.all.values() {
            rows.push(Row {
                title: vehicle_name(vehicle),
                detail: format!(
                    "{} · {}",
                    drive_stats(
                        vehicle.width_m(&self.values),
                        vehicle.max_speed(&self.values)
                    ),
                    driver_text(vehicle)
                ),
                entries: vec![
                    self.upgrade(vehicle, UpgradePath::Breite, "Breite", vehicle.breite_stufe),
                    self.upgrade(vehicle, UpgradePath::Tempo, "Tempo", vehicle.tempo_stufe),
                ],
            });
        }
        rows
    }

    fn upgrade(&self, vehicle: &Vehicle, path: UpgradePath, name: &str, level: u8) -> Entry {
        let price = catalog::upgrade_price(&self.values, vehicle.kind.key(), path, level);
        let (text, blocked) = match price {
            Some(price) => (money(price), self.unaffordable(price)),
            None if level >= 3 => ("voll".into(), Some("Schon voll ausgebaut.")),
            None => ("gesperrt".into(), Some("Bringt diesem Fahrzeug nichts.")),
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
        Entry {
            label: format!("{name} {comparison} · {text}"),
            click: Click::Upgrade(vehicle.id, path),
            blocked,
        }
    }

    fn supply(&self) -> Vec<Row> {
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
            detail: format!("{stats} · mehrfach kaufbar · vorhanden: {owned}"),
            entries: vec![Entry {
                label: format!("Bauen · {}{unit}", money(price)),
                blocked: self.unaffordable(price),
                click: Click::Build(mode),
            }],
        };
        vec![
            Row::heading("Bezahlt wird beim Bestätigen des Bauorts (G), Abbrechen mit X."),
            row(
                "Gasanschluss",
                format!("{} l/s · auf ein freies Gasfeld", number(s.gas_l_pro_s)),
                s.gasanschluss_preis,
                "",
                BuildMode::Gasanschluss,
                count(|k| matches!(k, BuildKind::Gasanschluss { .. })),
            ),
            row(
                "Pipeline",
                "Verlängert einen Gasanschluss".into(),
                s.pipeline_preis_pro_m,
                " pro m",
                BuildMode::Pipeline,
                count(|k| matches!(k, BuildKind::Pipeline { .. })),
            ),
            row(
                "Speicher",
                format!(
                    "{} kWh · lädt mit {} kW",
                    number(s.speicher_kwh),
                    number(s.ladeleistung_kw)
                ),
                s.speicher_preis,
                "",
                BuildMode::Speicher,
                count(|k| matches!(k, BuildKind::Speicher)),
            ),
            row(
                "Solarzelle",
                format!(
                    "{} kW · höchstens {} m vom Speicher",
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
        let auto = &self.values.automatisierung;
        let mut rows = vec![Row::heading(
            "Zuweisen gilt für das Feld, auf dem du gerade stehst.",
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
            rows.extend(self.repeatable(item, drive_stats(s.breite_m, s.tempo_m_pro_s), owned));
        }
        let free = (self.helpers.owned as usize).saturating_sub(self.helpers.assigned.len());
        for item in catalog::items(&self.values, Category::Helfer) {
            rows.extend(self.repeatable(
                item,
                format!("Fährt Arbeitsfahrzeuge ab Unimog · frei: {free}"),
                self.helpers.owned as usize,
            ));
        }

        let assignment = |hex: Option<HexId>, assign: Click, recall: Click, blocked| {
            vec![
                Entry {
                    label: "Auf dieses Feld".into(),
                    click: assign,
                    blocked,
                },
                Entry {
                    label: "Abberufen".into(),
                    click: recall,
                    blocked: hex.is_none().then_some("Hat gerade keinen Auftrag."),
                },
            ]
        };
        let field = |hex: Option<HexId>| match hex {
            Some(hex) => format!("Feld {}", hex.0),
            None => "ohne Auftrag".into(),
        };
        if !self.robots.all.is_empty() {
            rows.push(Row::heading("Eure Roboter"));
        }
        for robot in self.robots.all.values() {
            rows.push(Row {
                title: format!("{} {}", catalog::display_name(&robot.key), robot.id.0),
                detail: format!(
                    "{}{}",
                    field(robot.hex),
                    if robot.working { " · arbeitet" } else { "" }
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
            rows.push(Row::heading("Helfer auf euren Fahrzeugen"));
        }
        for vehicle in workers {
            let hex = self.helpers.assigned.get(&vehicle.id).copied();
            let blocked = if matches!(vehicle.driver, Some(Driver::Player(_))) {
                Some("Da sitzt schon jemand am Steuer.")
            } else if hex.is_none() && free == 0 {
                Some("Kein freier Helfer.")
            } else {
                None
            };
            rows.push(Row {
                title: vehicle_name(vehicle),
                detail: format!("{} · {}", field(hex), driver_text(vehicle)),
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

fn vehicle_name(vehicle: &Vehicle) -> String {
    format!(
        "{} {}",
        catalog::display_name(vehicle.kind.key()),
        vehicle.id.0
    )
}

fn driver_text(vehicle: &Vehicle) -> String {
    match vehicle.driver {
        Some(Driver::Player(id)) => format!("Spieler {} fährt", id.0 + 1),
        Some(Driver::Helper) => "Helfer fährt".into(),
        None => "steht frei".into(),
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

fn drive_stats(width_m: f64, speed: f64) -> String {
    if width_m > 0.0 {
        format!(
            "{} m²/s · {} m breit · {} m/s",
            number(width_m * speed),
            number(width_m),
            number(speed)
        )
    } else {
        format!("Transport, taut nicht auf · {} m/s", number(speed))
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
const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.45);
const PANEL: Color = Color::srgba(0.05, 0.07, 0.14, 0.96);
const ROW: Color = Color::srgba(1.0, 1.0, 1.0, 0.05);
const READY: Color = Color::srgb(0.11, 0.36, 0.37);
const READY_HOVER: Color = Color::srgb(0.16, 0.49, 0.49);
const BLOCKED: Color = Color::srgb(0.17, 0.19, 0.25);
const TEXT: Color = Color::srgb(0.95, 0.97, 1.0);
const TEXT_DIM: Color = Color::srgb(0.70, 0.75, 0.84);

/// Die eingebaute Bevy-Schrift kennt nur ASCII. Deshalb eine Systemschrift;
/// ohne sie werden Umlaute umschrieben.
#[derive(Resource, Default)]
struct ShopFont(Option<Handle<Font>>);

const FONT_PATHS: [&str; 5] = [
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
];

fn load_font(mut fonts: ResMut<Assets<Font>>, mut font: ResMut<ShopFont>) {
    font.0 = FONT_PATHS
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(|bytes| fonts.add(Font::from_bytes(bytes)));
}

impl ShopFont {
    fn text(&self, text: &str) -> Text {
        if self.0.is_some() {
            return Text::new(text);
        }
        let mut plain = String::new();
        for c in text.chars() {
            match c {
                'ä' => plain.push_str("ae"),
                'ö' => plain.push_str("oe"),
                'ü' => plain.push_str("ue"),
                'Ä' => plain.push_str("Ae"),
                'Ö' => plain.push_str("Oe"),
                'Ü' => plain.push_str("Ue"),
                'ß' => plain.push_str("ss"),
                '²' => plain.push('2'),
                '·' => plain.push('|'),
                '–' => plain.push('-'),
                c => plain.push(c),
            }
        }
        Text::new(plain)
    }

    fn label(&self, text: &str, size: f32, color: Color) -> impl Bundle + use<> {
        let mut font = TextFont::from_font_size(FontSize::Px(size));
        if let Some(handle) = &self.0 {
            font = font.with_font(handle.clone());
        }
        (self.text(text), font, TextColor(color))
    }
}

#[derive(Component, Clone, Copy, Debug)]
enum ShopButton {
    Tab(Tab),
    /// Zeile und Knopf darin
    Entry(usize, usize),
}

struct RowView {
    row: Row,
    title: Entity,
    detail: Option<Entity>,
    labels: Vec<Entity>,
}

/// Lokaler Fensterzustand. `rows` beschreibt genau die vorhandenen Entities.
#[derive(Resource, Default)]
struct ShopUi {
    tab: Tab,
    panel: Option<Panel>,
    rows: Vec<RowView>,
    /// Reiter gewechselt oder Fenster neu: Liste komplett aufbauen
    rebuild: bool,
    message: String,
    next_refresh: f32,
    pending: Option<PendingPurchase>,
}
struct PendingPurchase {
    click: Click,
    last_receipt: Option<u32>,
    title: String,
    since: f32,
}

#[derive(Clone, Copy)]
struct Panel {
    root: Entity,
    money: Entity,
    list: Entity,
    message: Entity,
}

fn sync_panel(
    mut commands: Commands,
    mode: Res<InputMode>,
    font: Res<ShopFont>,
    mut ui: ResMut<ShopUi>,
) {
    let open = *mode == InputMode::Shop;
    match ui.panel {
        Some(panel) if !open => {
            commands.entity(panel.root).despawn();
            ui.panel = None;
            ui.rows.clear();
        }
        None if open => {
            ui.panel = Some(spawn_panel(&mut commands, &font));
            ui.rows.clear();
            ui.rebuild = true;
            ui.message.clear();
        }
        _ => {}
    }
}

fn spawn_panel(commands: &mut Commands, font: &ShopFont) -> Panel {
    let money = commands
        .spawn(font.label("", 24.0, palette::ACCENT_TEAL))
        .id();
    let message = commands
        .spawn((
            font.label("", 17.0, palette::ACCENT_TEAL),
            Node {
                min_height: px(24),
                ..default()
            },
        ))
        .id();
    let header = commands
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child(font.label("Shop · schließen mit B oder Escape", 24.0, TEXT))
        .add_child(money)
        .id();
    let tabs = commands
        .spawn(Node {
            column_gap: px(8),
            ..default()
        })
        .id();
    for (tab, name) in TABS {
        let (button, _) = spawn_button(commands, font, name, ShopButton::Tab(tab));
        commands.entity(tabs).add_child(button);
    }
    let list = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                flex_grow: 1.0,
                flex_basis: px(0),
                min_height: px(0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollArea,
        ))
        .id();
    let window = commands
        .spawn((
            Node {
                width: percent(92),
                max_width: px(1050),
                height: percent(86),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(20)),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .add_children(&[header, tabs, list, message])
        .id();
    let root = commands
        .spawn((
            Name::new("Shop"),
            TabGroup::modal(),
            DespawnOnExit(GameState::Playing),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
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
        root,
        money,
        list,
        message,
    }
}

fn spawn_button(
    commands: &mut Commands,
    font: &ShopFont,
    text: &str,
    button: ShopButton,
) -> (Entity, Entity) {
    let label = commands.spawn(font.label(text, 17.0, TEXT)).id();
    let entity = commands
        .spawn((
            button,
            WidgetButton,
            TabIndex(0),
            WidgetKey(format!("shop:{button:?}")),
            Hovered::default(),
            Node {
                padding: UiRect::axes(px(12), px(7)),
                justify_content: JustifyContent::Center,
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(px(4)),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BorderColor::all(Color::NONE),
            BackgroundColor(BLOCKED),
        ))
        .add_child(label)
        .id();
    (entity, label)
}

fn spawn_row(
    commands: &mut Commands,
    font: &ShopFont,
    list: Entity,
    index: usize,
    row: Row,
) -> RowView {
    let heading = row.is_heading();
    let title = commands
        .spawn(if heading {
            font.label(&row.title, 16.0, TEXT_DIM)
        } else {
            font.label(&row.title, 19.0, TEXT)
        })
        .id();
    let texts = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            row_gap: px(2),
            ..default()
        })
        .add_child(title)
        .id();
    let detail = (!heading).then(|| {
        let detail = commands.spawn(font.label(&row.detail, 15.0, TEXT_DIM)).id();
        commands.entity(texts).add_child(detail);
        detail
    });
    let line = commands
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                flex_shrink: 0.0,
                padding: UiRect::axes(px(12), px(if heading { 4 } else { 8 })),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(if heading { Color::NONE } else { ROW }),
        ))
        .add_child(texts)
        .id();
    let mut labels = Vec::new();
    for (i, entry) in row.entries.iter().enumerate() {
        let (button, label) =
            spawn_button(commands, font, &entry.label, ShopButton::Entry(index, i));
        commands
            .entity(button)
            .insert(WidgetKey(format!("shop-entry:{:?}", entry.click)));
        commands.entity(line).add_child(button);
        labels.push(label);
    }
    commands.entity(list).add_child(line);
    RowView {
        row,
        title,
        detail,
        labels,
    }
}

/// Gleicht das offene Fenster mit dem Spielstand ab. Im Normalfall ändern sich
/// nur Texte; neue Entities gibt es bei anderem Aufbau und nie, solange die
/// Maustaste unten ist. So geht kein Klick verloren.
fn purchase_status(
    time: Res<Time>,
    stock: Stock,
    mut ui: ResMut<ShopUi>,
    mut signals: ResMut<UiSignals>,
    feedback: Res<PurchaseFeedback>,
    mut toasts: ResMut<Toasts>,
) {
    let Some(pending) = ui.pending.as_ref() else {
        return;
    };
    let receipt = feedback.0.get(&stock.local.0).filter(|r| {
        Some(r.seq) != pending.last_receipt
            && match (&pending.click, &r.kind) {
                (Click::Buy(a), PurchaseKind::Buy(b)) => a == b,
                (Click::Upgrade(a, p), PurchaseKind::Upgrade(b, q)) => a == b && p == q,
                _ => false,
            }
    });
    if let Some(receipt) = receipt {
        let title = pending.title.clone();
        let success = receipt.reason.is_none();
        ui.message = match &receipt.reason {
            None => format!("Bestätigt: {title}"),
            Some(reason) => format!("{title}: {reason}"),
        };
        if ui.panel.is_none() {
            toasts.0.push(ui.message.clone());
        }
        ui.pending = None;
        signals.emit(if success {
            UiSignal::Purchase
        } else {
            UiSignal::Reject
        });
        ui.next_refresh = 0.;
        return;
    }
    if time.elapsed_secs() - pending.since > 4. {
        ui.message = format!(
            "Keine eigene Hostquittung für {} erhalten. Gemeinsamen Bestand prüfen.",
            pending.title
        );
        ui.pending = None;
        signals.emit(UiSignal::Reject);
        ui.next_refresh = 0.;
    }
}
/// Bauten werden außerhalb des Shops bestätigt; Ergebnis ebenfalls lokal sichtbar.
fn placement_feedback(
    local: Res<LocalPlayer>,
    feedback: Res<PurchaseFeedback>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    mut seen: Local<(u64, Option<u32>)>,
    mut signals: ResMut<UiSignals>,
    mut toasts: ResMut<Toasts>,
) {
    let current_epoch = epoch.map_or(0, |e| e.0);
    if seen.0 != current_epoch {
        *seen = (current_epoch, None);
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
            signals.emit(UiSignal::Purchase);
        }
    }
}

fn refresh_panel(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    font: Res<ShopFont>,
    stock: Stock,
    mut ui: ResMut<ShopUi>,
    mut texts: Query<&mut Text>,
    mut scroll: Query<&mut ScrollPosition>,
    keys: Query<(&WidgetKey, Entity)>,
    mut focus: ResMut<InputFocus>,
) {
    let Some(panel) = ui.panel else {
        return;
    };
    let now = time.elapsed_secs();
    if !ui.rebuild && now < ui.next_refresh {
        return;
    }
    ui.next_refresh = now + REFRESH_S;
    let ui = &mut *ui;
    let mut set = |entity: Entity, text: &str| {
        if let Ok(mut old) = texts.get_mut(entity) {
            old.set_if_neq(font.text(text));
        }
    };
    // Abrunden, damit ein knapp zu teurer Artikel nicht bezahlbar aussieht.
    let balance = (stock.ledger.money * 100.0 + 1e-6).floor() / 100.0;
    set(panel.money, &format!("Teamkonto: {}", money(balance)));
    set(panel.message, &ui.message);

    let mut rows = stock.rows(ui.tab);
    if rows.iter().all(|row| row.is_heading()) {
        rows.push(Row::heading("Hier gibt es noch nichts zu kaufen."));
    }
    let same = !ui.rebuild
        && rows.len() == ui.rows.len()
        && rows
            .iter()
            .zip(&ui.rows)
            .all(|(new, old)| new.same_layout(&old.row));
    if same {
        for (new, view) in rows.into_iter().zip(&mut ui.rows) {
            if new == view.row {
                continue;
            }
            set(view.title, &new.title);
            if let Some(detail) = view.detail {
                set(detail, &new.detail);
            }
            for (entry, label) in new.entries.iter().zip(&view.labels) {
                set(*label, &entry.label);
            }
            view.row = new;
        }
        return;
    }
    if mouse.pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left) {
        // Nach einem Reiterwechsel gleich im nächsten Bild erneut versuchen.
        return;
    }
    if ui.rebuild
        && let Ok(mut position) = scroll.get_mut(panel.list)
    {
        position.0 = Vec2::ZERO;
    }
    let target = focus
        .get()
        .and_then(|entity| keys.get(entity).ok())
        .map(|(key, _)| key.0.clone());
    ui.rebuild = false;
    commands.entity(panel.list).despawn_children();
    ui.rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| spawn_row(&mut commands, &font, panel.list, i, row))
        .collect();
    if let Some(target) = target {
        commands.queue(move |world: &mut World| {
            let found = world
                .query::<(Entity, &WidgetKey)>()
                .iter(world)
                .find(|(_, key)| key.0 == target)
                .map(|(e, _)| e);
            if let Some(e) = found {
                world
                    .resource_mut::<InputFocus>()
                    .set(e, FocusCause::Navigated);
            }
        });
    }
}

fn style_buttons(
    ui: Res<ShopUi>,
    mut buttons: Query<(&ShopButton, &Hovered, &Children, &mut BackgroundColor)>,
    mut colors: Query<&mut TextColor>,
    focus: Res<InputFocus>,
    mut borders: Query<(Entity, &mut BorderColor), With<ShopButton>>,
) {
    for (entity, mut border) in &mut borders {
        border.set_if_neq(BorderColor::all(if focus.get() == Some(entity) {
            crate::menu::widgets::WARM
        } else {
            Color::NONE
        }));
    }
    for (button, hovered, children, mut background) in &mut buttons {
        let active = match *button {
            ShopButton::Tab(tab) => tab == ui.tab,
            ShopButton::Entry(row, i) => ui
                .rows
                .get(row)
                .and_then(|view| view.row.entries.get(i))
                .is_some_and(|entry| entry.blocked.is_none()),
        };
        let clickable = active || matches!(button, ShopButton::Tab(_));
        background.set_if_neq(BackgroundColor(
            match (active, hovered.get() && clickable) {
                (_, true) => READY_HOVER,
                (true, false) => READY,
                (false, false) => BLOCKED,
            },
        ));
        for child in children {
            if let Ok(mut color) = colors.get_mut(*child) {
                color.set_if_neq(TextColor(if clickable { TEXT } else { TEXT_DIM }));
            }
        }
    }
}

/// Knopf ausgelöst: Action losschicken. Ob sie gilt, entscheidet der Host.
fn on_activate(
    activate: On<Activate>,
    buttons: Query<&ShopButton>,
    grid: Option<Res<PlanetGrid>>,
    stock: Stock,
    time: Res<Time>,
    feedback: Res<PurchaseFeedback>,
    mut signals: ResMut<UiSignals>,
    mut ui: ResMut<ShopUi>,
    mut mode: ResMut<InputMode>,
    mut build: ResMut<BuildMode>,
    mut outbox: ResMut<Outbox>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if *mode != InputMode::Shop {
        return;
    }
    let (row, i) = match *button {
        ShopButton::Tab(tab) => {
            if ui.tab != tab {
                ui.tab = tab;
                ui.rebuild = true;
                if ui.pending.is_none() {
                    ui.message.clear();
                }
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
    if let Some(reason) = entry.blocked {
        ui.message = reason.into();
        signals.emit(UiSignal::Reject);
        return;
    }
    let (Some(grid), Some(player)) = (grid, stock.players.get(stock.local.0)) else {
        return;
    };
    let up = player.pose.pos.normalize_or(DVec3::Z);
    let here = grid.hex_at(up);
    let purchase = stock.count(&entry.click).is_some();
    if purchase || matches!(entry.click, Click::Build(_)) {
        if ui.pending.is_some() {
            ui.message = "Vorherigen Auftrag abwarten.".into();
            signals.emit(UiSignal::Reject);
            return;
        }
        if purchase {
            ui.pending = Some(PendingPurchase {
                click: entry.click.clone(),
                last_receipt: feedback.0.get(&stock.local.0).map(|r| r.seq),
                title: title.clone(),
                since: time.elapsed_secs(),
            });
        }
    }
    let (kind, message) = match entry.click {
        Click::Build(kind) => {
            *build = kind;
            *mode = InputMode::Play;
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
    outbox.push(kind);
    signals.emit(UiSignal::Activate);
    ui.message = message;
}

fn assigned(title: &str, assign: bool, hex: HexId) -> String {
    if assign {
        format!("{title}: Auftrag für Feld {}", hex.0)
    } else {
        format!("{title}: abberufen")
    }
}

/// Oberflächenpunkt in Blickrichtung, `distance_m` Bogenlänge vor den Füßen.
fn point_ahead(pose: &PlayerPose, radius: f64, distance_m: f64) -> DVec3 {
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
