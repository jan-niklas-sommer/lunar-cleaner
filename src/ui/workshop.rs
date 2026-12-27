//! E129/E130 actual production fieldbook section. Same menu, native Button/
//! Activate/TabIndex and Outbox, no modal or second simulation/ledger.
use crate::{
    game::{
        base_hangar::{BerthId, BerthPhase, ExistingUnit, HangarCommand, HangarStatus},
        station_runtime::{AssetGate, Outcome, StationView},
    },
    input::InputMode,
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    models::base_workshop::{StationStage, WorkshopStatus},
    net::sync::NetStatus,
    preferences::{LocalLanguage, Preferences},
    session::{
        FrozenCampaignProfile, GameState, LocalPlayer, Outbox, Players, Role, SnapshotEpoch,
        types::{ActionKind, PlayerId},
    },
};
use bevy::{
    ecs::{hierarchy::ChildSpawnerCommands, world::CommandQueue},
    input_focus::{FocusCause, InputFocus, tab_navigation::TabIndex},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
};
use std::collections::BTreeMap;
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const INK: Color = Color::srgb_u8(23, 61, 66);
const RUST: Color = Color::srgb_u8(126, 65, 41);
const SLOTS: [BerthId; 5] = [
    BerthId::Aircraft,
    BerthId::RobotLeft,
    BerthId::RobotRight,
    BerthId::StoreLeft,
    BerthId::StoreRight,
];
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
struct Selection {
    epoch: u64,
    indices: BTreeMap<BerthId, usize>,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum StationControl {
    BuyWorkshop,
    Hangar(HangarCommand),
    Cycle(BerthId),
}
#[derive(Component, Default)]
struct StationPanel {
    last: Option<RefreshKey>,
}
#[derive(Clone, PartialEq)]
struct RefreshKey {
    epoch: u64,
    lang: LocalLanguage,
    actor: PlayerId,
    access: bool,
    view: StationView,
    selection: Selection,
}
fn label_slot(slot: BerthId, l: LocalLanguage) -> &'static str {
    match slot {
        BerthId::Aircraft => l.text("Flugzeughalle", "Aircraft bay"),
        BerthId::RobotLeft => l.text("Roboter links", "Robot left"),
        BerthId::RobotRight => l.text("Roboter rechts", "Robot right"),
        BerthId::StoreLeft => l.text("Lager links", "Storage left"),
        BerthId::StoreRight => l.text("Lager rechts", "Storage right"),
    }
}
fn label_unit(u: ExistingUnit, l: LocalLanguage) -> String {
    match u {
        ExistingUnit::Aircraft(id) => format!("Cessna #{}", id.0),
        ExistingUnit::Robot(id) => format!("{} #{}", l.text("Roboter", "Robot"), id.0),
        ExistingUnit::Store(id) => format!("{} #{}", l.text("Speicher", "Storage"), id.0),
    }
}
fn label_asset(a: AssetGate, l: LocalLanguage) -> &'static str {
    match a {
        AssetGate::Missing => l.text(
            "Originalmodell fehlt – keine Abbuchung.",
            "Original model missing – no charge.",
        ),
        AssetGate::Loading => l.text(
            "Modell und Kollisionsanker werden geprüft.",
            "Checking model and collision anchors.",
        ),
        AssetGate::Invalid => l.text(
            "Modell / Kollisionsgeometrie passt nicht zum Standort.",
            "Model / collision geometry does not fit this site.",
        ),
        AssetGate::Verified => l.text(
            "Native Modellanker + Kollisionskörper geprüft.",
            "Native model anchors and colliders verified.",
        ),
    }
}
fn workshop_status(s: Option<WorkshopStatus>, l: LocalLanguage) -> &'static str {
    match s {
        Some(WorkshopStatus::Ready) => l.text("Bereit zum Ausbau", "Ready to expand"),
        Some(WorkshopStatus::AlreadyOwned | WorkshopStatus::Purchased) => {
            l.text("Werkstatt gekauft", "Workshop purchased")
        }
        Some(WorkshopStatus::MissingResearch) => {
            l.text("Ingenieurwesen I erforderlich", "Engineering I required")
        }
        Some(WorkshopStatus::AwaitingAssets) => l.text(
            "Native Bau- und Fahrwegprüfung steht aus",
            "Awaiting native building and drive path verification",
        ),
        Some(WorkshopStatus::UnsafeTerrain) => {
            l.text("Rampenzugang nicht sicher", "Ramp access unsafe")
        }
        Some(WorkshopStatus::Occupied(_)) => l.text(
            "Spieler/Fahrzeug/Bau belegt den Ausbau",
            "Player, vehicle or building blocks expansion",
        ),
        Some(WorkshopStatus::InsufficientFunds) => {
            l.text("Teamgeld reicht nicht", "Not enough team funds")
        }
        Some(
            WorkshopStatus::LayoutMismatch
            | WorkshopStatus::ResearchMismatch
            | WorkshopStatus::InvalidPrice
            | WorkshopStatus::UnsupportedStage,
        ) => l.text("Stationsprofil ungültig", "Station profile invalid"),
        Some(
            WorkshopStatus::Unauthorized
            | WorkshopStatus::InvalidSequence
            | WorkshopStatus::StaleOrder
            | WorkshopStatus::LedgerDuplicate,
        ) => l.text("Auftrag nicht bestätigt", "Request not confirmed"),
        None => l.text(
            "Noch kein autoritativer Standort",
            "No authoritative site yet",
        ),
    }
}
fn hangar_status(s: Option<HangarStatus>, l: LocalLanguage) -> &'static str {
    match s {
        Some(HangarStatus::Ready) => l.text("Bereit für Hangar", "Hangar ready"),
        Some(HangarStatus::AlreadyOwned | HangarStatus::Purchased) => {
            l.text("Hangar gekauft", "Hangar purchased")
        }
        Some(HangarStatus::WorkshopRequired) => {
            l.text("Werkstatt zuerst ausbauen", "Expand workshop first")
        }
        Some(HangarStatus::AwaitingAssets) => l.text(
            "Native Bau- und Fahrwegprüfung steht aus",
            "Awaiting native building and drive path verification",
        ),
        Some(HangarStatus::Occupied) => {
            l.text("Stellplatz / Fahrweg besetzt", "Bay / route occupied")
        }
        Some(HangarStatus::UnsafeSupport) => l.text(
            "Zugang oder Untergrund unsicher",
            "Access or support unsafe",
        ),
        Some(HangarStatus::InsufficientFunds) => {
            l.text("Teamgeld reicht nicht", "Not enough team funds")
        }
        Some(HangarStatus::AwaitDoor) => {
            l.text("Tor nicht frei / geöffnet", "Door not clear / open")
        }
        Some(HangarStatus::NotParked) => l.text(
            "Bestand muss tatsächlich am Stellplatz stehen",
            "Unit must be physically parked",
        ),
        Some(HangarStatus::UnitBusy) => l.text(
            "Einheit hat aktiven Fahrer oder Auftrag",
            "Unit has an active driver or job",
        ),
        Some(HangarStatus::DuplicateSlot | HangarStatus::DuplicateUnit) => l.text(
            "Bestand / Stellplatz bereits zugewiesen",
            "Unit / bay already assigned",
        ),
        Some(HangarStatus::Reserved) => l.text("Stellplatz reserviert", "Bay reserved"),
        Some(HangarStatus::Departing) => l.text("Ausfahrt bestätigt", "Departure confirmed"),
        Some(HangarStatus::Released) => l.text("Stellplatz freigegeben", "Bay released"),
        Some(_) => l.text(
            "Stationsauftrag nicht bestätigt",
            "Station request not confirmed",
        ),
        None => l.text(
            "Noch kein autoritativer Hangarstandort",
            "No authoritative hangar site yet",
        ),
    }
}
fn eligible_units(v: &StationView, slot: BerthId) -> Vec<ExistingUnit> {
    v.existing_units
        .iter()
        .copied()
        .filter(|u| {
            matches!(
                (*u, slot),
                (ExistingUnit::Aircraft(_), BerthId::Aircraft)
                    | (
                        ExistingUnit::Robot(_),
                        BerthId::RobotLeft | BerthId::RobotRight
                    )
                    | (
                        ExistingUnit::Store(_),
                        BerthId::StoreLeft | BerthId::StoreRight
                    )
            )
        })
        .filter(|u| !v.assignments.values().any(|a| a.unit == *u))
        .collect()
}
fn disposition(v: &StationView) -> bool {
    v.active
        && v.stage >= StationStage::Hangar
        && v.hangar_asset == AssetGate::Verified
        && v.hangar_route_ready
}
fn enabled(v: &StationView, c: StationControl) -> bool {
    match c {
        StationControl::BuyWorkshop => v.workshop_enabled(),
        StationControl::Hangar(HangarCommand::Buy) => v.hangar_enabled(),
        StationControl::Cycle(slot) => {
            disposition(v)
                && !v.assignments.contains_key(&slot)
                && eligible_units(v, slot).len() > 1
        }
        StationControl::Hangar(HangarCommand::Reserve { slot, unit }) => {
            disposition(v)
                && !v.assignments.contains_key(&slot)
                && eligible_units(v, slot).contains(&unit)
                && (!slot.mobile() || v.open_doors.contains(&slot))
        }
        StationControl::Hangar(HangarCommand::Depart { slot, unit }) => {
            disposition(v)
                && slot.mobile()
                && v.open_doors.contains(&slot)
                && v.assignments
                    .get(&slot)
                    .is_some_and(|a| a.unit == unit && a.phase == BerthPhase::Parked)
        }
        StationControl::Hangar(HangarCommand::Release { slot, unit }) => {
            disposition(v)
                && v.assignments.get(&slot).is_some_and(|a| {
                    a.unit == unit && (!slot.mobile() || a.phase != BerthPhase::Parked)
                })
        }
    }
}
fn activate(
    event: On<Activate>,
    buttons: Query<&StationControl, Without<InteractionDisabled>>,
    mode: Option<Res<InputMode>>,
    game: Option<Res<State<GameState>>>,
    profile: Option<Res<FrozenCampaignProfile>>,
    role: Option<Res<Role>>,
    net: Option<Res<NetStatus>>,
    local: Option<Res<LocalPlayer>>,
    players: Option<Res<Players>>,
    epoch: Option<Res<SnapshotEpoch>>,
    view: Option<Res<StationView>>,
    mut select: ResMut<Selection>,
    mut outbox: ResMut<Outbox>,
    mut signals: ResMut<UiSignals>,
) {
    if mode.as_deref() != Some(&InputMode::Menu)
        || game.as_ref().is_none_or(|s| *s.get() != GameState::Playing)
        || profile.is_none()
    {
        return;
    }
    let (Some(v), Some(local), Some(players), Some(epoch), Some(role)) =
        (view, local, players, epoch, role)
    else {
        return;
    };
    if !players.get(local.0).is_some_and(|p| p.connected)
        || (*role == Role::Guest && net.as_deref() != Some(&NetStatus::Connected))
    {
        return;
    }
    let Ok(&c) = buttons.get(event.entity) else {
        return;
    };
    if !enabled(&v, c) {
        return;
    }
    match c {
        StationControl::BuyWorkshop => outbox.push(ActionKind::WorkshopPurchase {
            target: StationStage::Workshop,
        }),
        StationControl::Hangar(command) => outbox.push(ActionKind::Hangar { command }),
        StationControl::Cycle(slot) => {
            if select.epoch != epoch.0 {
                *select = Selection {
                    epoch: epoch.0,
                    ..default()
                };
            }
            let n = eligible_units(&v, slot).len();
            let i = select.indices.entry(slot).or_default();
            *i = (*i + 1) % n;
        }
    }
    signals.emit(UiSignal::Activate);
}
fn control(
    p: &mut ChildSpawnerCommands,
    caption: String,
    control: StationControl,
    available: bool,
) {
    let style = if available {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Quiet
    };
    let mut button = p.spawn((
        Button,
        control,
        WidgetKey(format!("station:{control:?}")),
        theme::button_node(style),
    ));
    if available {
        button.insert(TabIndex(0));
    } else {
        button.insert(InteractionDisabled);
    }
    button.with_children(|c| theme::button_content(c, caption, None, style));
}
fn card(p: &mut ChildSpawnerCommands, color: Color, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            width: percent(100.),
            min_width: px(0.),
            padding: UiRect::all(px(14.)),
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::all(px(12.)),
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            ..default()
        },
        BackgroundColor(color),
        BorderColor::all(INK),
    ))
    .with_children(f);
}
fn currency(v: Option<f64>) -> String {
    v.filter(|p| p.is_finite() && *p >= 0.)
        .map_or("—".into(), |p| format!("{p:.0} €"))
}
fn render(p: &mut ChildSpawnerCommands, key: &RefreshKey) {
    let v = &key.view;
    let l = key.lang;
    if !v.active {
        return;
    }
    theme::label(
        p,
        l.text("Stationsausbau", "Station expansion"),
        TypeRole::Heading,
    );
    if v.unavailable {
        theme::label_color(
            p,
            l.text(
                "Für diesen gefrorenen Plan ist kein sicherer Ausbaustandort bestätigt.",
                "No safe expansion site is confirmed for this frozen world profile.",
            ),
            TypeRole::Body,
            RUST,
        );
    }
    card(p, PAPER, |c| {
        theme::label(
            c,
            l.text("01 Werkstatt & Garage", "01 Workshop & garage"),
            TypeRole::Heading,
        );
        theme::label(c, workshop_status(v.workshop_status, l), TypeRole::Body);
        use crate::vehicles::recovery::{availability,RecoveryAvailability};
        theme::label_color(c,
            match availability(){
                RecoveryAvailability::NoApprovedAnchors=>l.text(
                    "Fahrzeugbergung: noch gesperrt. Freigegebene Zugpunkte und Bergungsregeln fehlen.",
                    "Vehicle recovery: locked. Reviewed tow anchors and recovery rules are missing."),
                RecoveryAvailability::NoFrozenRulesAndProtocol=>l.text(
                    "Fahrzeugbergung: noch gesperrt. Die bestätigten Regeln und Koop-Aktionsroute fehlen.",
                    "Vehicle recovery: locked. Confirmed rules and the co-op action route are missing."),
            },TypeRole::Caption,RUST);
        theme::label_color(
            c,
            label_asset(v.workshop_asset, l),
            TypeRole::Caption,
            if v.workshop_asset == AssetGate::Verified {
                INK
            } else {
                RUST
            },
        );
        if !v.workshop_route_ready {
            theme::label_color(
                c,
                l.text(
                    "E109 Fahrzeugrampe und sichere Kollisionsroute noch nicht bestätigt.",
                    "E109 vehicle ramp and safe collision route not yet verified.",
                ),
                TypeRole::Caption,
                RUST,
            );
        }
        if v.stage < StationStage::Workshop {
            control(
                c,
                format!(
                    "{} · {}",
                    l.text("Werkstatt ausbauen", "Build workshop"),
                    currency(v.workshop_price)
                ),
                StationControl::BuyWorkshop,
                key.access && enabled(v, StationControl::BuyWorkshop),
            );
        }
    });
    card(p, MINT, |c| {
        theme::label(
            c,
            l.text("02 Hangar, Lager & Roboter", "02 Hangar, storage & robots"),
            TypeRole::Heading,
        );
        theme::label(c, hangar_status(v.hangar_status, l), TypeRole::Body);
        theme::label_color(
            c,
            label_asset(v.hangar_asset, l),
            TypeRole::Caption,
            if v.hangar_asset == AssetGate::Verified {
                INK
            } else {
                RUST
            },
        );
        if !v.hangar_route_ready {
            theme::label_color(
                c,
                l.text(
                    "E109 getrennte Fahr-/Roboterroute noch nicht bestätigt.",
                    "E109 independent aircraft/robot route not yet verified.",
                ),
                TypeRole::Caption,
                RUST,
            );
        }
        if v.stage < StationStage::Hangar {
            let ctl = StationControl::Hangar(HangarCommand::Buy);
            control(
                c,
                format!(
                    "{} · {}",
                    l.text("Hangar ausbauen", "Build hangar"),
                    currency(v.hangar_price)
                ),
                ctl,
                key.access && enabled(v, ctl),
            );
            return;
        }
        for slot in SLOTS {
            card(c, PAPER, |row| {
                theme::label(row, label_slot(slot, l), TypeRole::Body);
                if let Some(a) = v.assignments.get(&slot) {
                    let phase = match a.phase {
                        BerthPhase::Reserved => l.text("Reserviert", "Reserved"),
                        BerthPhase::Parked => l.text("Geparkt", "Parked"),
                        BerthPhase::Departing => l.text("Ausfahrt", "Departing"),
                    };
                    theme::label(
                        row,
                        format!("{} · {}", label_unit(a.unit, l), phase),
                        TypeRole::Caption,
                    );
                    if let Some(kwh) = v.stored_kwh.get(&slot) {
                        theme::label(row, format!("{kwh:.1} kWh"), TypeRole::Metric);
                    }
                    if slot.mobile() && a.phase == BerthPhase::Parked {
                        let ctl =
                            StationControl::Hangar(HangarCommand::Depart { slot, unit: a.unit });
                        control(
                            row,
                            l.text("Ausfahrt freigeben", "Depart").into(),
                            ctl,
                            key.access && enabled(v, ctl),
                        );
                    }
                    let ctl = StationControl::Hangar(HangarCommand::Release { slot, unit: a.unit });
                    control(
                        row,
                        l.text("Zuweisung lösen", "Release bay").into(),
                        ctl,
                        key.access && enabled(v, ctl),
                    );
                } else {
                    let units = eligible_units(v, slot);
                    if units.is_empty() {
                        theme::label(
                            row,
                            l.text(
                                "Kein freier vorhandener Bestand",
                                "No available existing unit",
                            ),
                            TypeRole::Caption,
                        );
                    } else {
                        let unit = units
                            [key.selection.indices.get(&slot).copied().unwrap_or(0) % units.len()];
                        theme::label(row, label_unit(unit, l), TypeRole::Caption);
                        let cycle = StationControl::Cycle(slot);
                        control(
                            row,
                            l.text("Andere Einheit", "Other unit").into(),
                            cycle,
                            key.access && enabled(v, cycle),
                        );
                        let reserve = StationControl::Hangar(HangarCommand::Reserve { slot, unit });
                        control(
                            row,
                            l.text("Stellplatz reservieren", "Reserve bay").into(),
                            reserve,
                            key.access && enabled(v, reserve),
                        );
                    }
                }
                if slot.mobile() && !v.open_doors.contains(&slot) {
                    theme::label_color(
                        row,
                        l.text(
                            "Tor nicht als geöffnet bestätigt.",
                            "Door not confirmed open.",
                        ),
                        TypeRole::Caption,
                        RUST,
                    );
                }
            });
        }
        if v.omitted_units > 0 {
            theme::label(
                c,
                format!(
                    "{} {}",
                    v.omitted_units,
                    l.text(
                        "weitere Einheiten – Auswahlliste begrenzt",
                        "additional units – display list bounded"
                    )
                ),
                TypeRole::Caption,
            );
        }
    });
    if let Some(r) = v.receipts.get(&key.actor) {
        card(p, APRICOT, |c| {
            let status = match r {
                Outcome::Workshop(r) => workshop_status(Some(r.status), l),
                Outcome::Hangar(r) => hangar_status(Some(r.status), l),
            };
            theme::label(c, status, TypeRole::Body);
        });
    }
}
/// Mount inside existing production body (beside the actual garage panel).
pub(super) fn mount_station(p: &mut ChildSpawnerCommands) {
    p.spawn((
        StationPanel::default(),
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_shrink: 0.,
            flex_direction: FlexDirection::Column,
            row_gap: px(9.),
            ..default()
        },
    ));
}
/// Invoked by the existing production-page refresh before Cozy decoration.
/// Preserve native focus by real WidgetKey across changed host view/locale.
pub(super) fn refresh_station(world: &mut World) {
    let targets: Vec<_> = {
        let mut q = world.query::<(Entity, &StationPanel)>();
        q.iter(world).map(|(e, p)| (e, p.last.clone())).collect()
    };
    if targets.is_empty() {
        return;
    }
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
    let l = world
        .get_resource::<Preferences>()
        .map_or(LocalLanguage::De, |p| p.language);
    let actor = world
        .get_resource::<LocalPlayer>()
        .map_or(PlayerId::HOST, |p| p.0);
    let mut v = world
        .get_resource::<StationView>()
        .cloned()
        .unwrap_or_default();
    if !world.contains_resource::<FrozenCampaignProfile>() {
        v = StationView::default();
    } else {
        v.active = true;
    }
    let mut selection = world
        .get_resource::<Selection>()
        .cloned()
        .unwrap_or_default();
    if selection.epoch != epoch {
        selection = Selection { epoch, ..default() };
        world.insert_resource(selection.clone());
    }
    let access = world
        .get_resource::<State<GameState>>()
        .is_some_and(|s| *s.get() == GameState::Playing)
        && world.get_resource::<InputMode>() == Some(&InputMode::Menu)
        && world
            .get_resource::<Players>()
            .and_then(|p| p.get(actor))
            .is_some_and(|p| p.connected)
        && (world.get_resource::<Role>() != Some(&Role::Guest)
            || world.get_resource::<NetStatus>() == Some(&NetStatus::Connected));
    let key = RefreshKey {
        epoch,
        lang: l,
        actor,
        access,
        view: v,
        selection,
    };
    for (entity, old) in targets {
        if old.as_ref() == Some(&key) {
            continue;
        }
        let focus = world
            .get_resource::<InputFocus>()
            .and_then(InputFocus::get)
            .and_then(|id| {
                let mut cursor = id;
                for _ in 0..15 {
                    if cursor == entity {
                        return world.get::<WidgetKey>(id).map(|w| w.0.clone());
                    }
                    cursor = world.get::<ChildOf>(cursor)?.parent();
                }
                None
            });
        let mut queue = CommandQueue::default();
        {
            let mut cmd = Commands::new(&mut queue, world);
            cmd.entity(entity)
                .despawn_children()
                .insert(StationPanel {
                    last: Some(key.clone()),
                })
                .with_children(|c| render(c, &key));
        }
        queue.apply(world);
        if let Some(want) = focus {
            let next = {
                let mut q=world.query_filtered::<(Entity,&WidgetKey),(With<StationControl>,Without<InteractionDisabled>)>();
                q.iter(world)
                    .find_map(|(id, k)| (k.0 == want).then_some(id))
            };
            if let Some(mut f) = world.get_resource_mut::<InputFocus>() {
                if let Some(id) = next {
                    f.set(id, FocusCause::Navigated);
                } else {
                    f.clear();
                }
            }
        }
    }
}
pub struct WorkshopUiPlugin;
impl Plugin for WorkshopUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selection>().add_observer(activate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e129_station_controls_fail_closed_on_missing_art_or_drive() {
        let mut v = StationView {
            active: true,
            workshop_status: Some(WorkshopStatus::Ready),
            ..default()
        };
        assert!(!enabled(&v, StationControl::BuyWorkshop));
        v.workshop_asset = AssetGate::Verified;
        assert!(!enabled(&v, StationControl::BuyWorkshop));
        v.workshop_route_ready = true;
        assert!(enabled(&v, StationControl::BuyWorkshop));
        assert!(!enabled(&v, StationControl::Hangar(HangarCommand::Buy)));
    }
    #[test]
    fn e135_actual_workshop_read_only_recovery_status_has_no_action(){
        for lang in [LocalLanguage::De,LocalLanguage::En]{
            let mut world=World::new();
            let key=RefreshKey{epoch:1,lang,actor:PlayerId::HOST,access:true,
                view:StationView{active:true,..default()},selection:Selection::default()};
            let mut queue=CommandQueue::default();
            {let mut commands=Commands::new(&mut queue,&world);commands.spawn(Node::default()).with_children(|c|render(c,&key));}
            queue.apply(&mut world);
            let name=lang.text("Fahrzeugbergung: noch gesperrt.","Vehicle recovery: locked.");
            let label=world.query::<(Entity,&Text)>().iter(&world).find_map(|(e,t)|t.0.starts_with(name).then_some(e)).expect("actual localized native status");
            let mut node=Some(label);
            while let Some(e)=node{assert!(world.get::<Button>(e).is_none());assert!(world.get::<WidgetKey>(e).is_none());node=world.get::<ChildOf>(e).map(|p|p.parent());}
        }
    }

}
