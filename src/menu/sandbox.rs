//! E162 native Sandbox fieldbook; mount inside the existing pause-menu
//! ShellPanel/TabGroup. These widgets emit only explicitly typed sandbox
//! intentions. No developer console, external command string or direct write.
use crate::{
    economy::{ledger::Ledger, research::ResearchState},
    game::sandbox::{
        self, DayPhase, Permission, ReceiptKind, Rejection, Request, ResetCapability, SampleSize,
        SandboxReplica, Snapshot, WeatherChoice,
    },
    input::InputMode,
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{UiSignal, UiSignals, WidgetKey},
    },
    net::sync::{NetRequests, NetStatus},
    planet::grid::PlanetGrid,
    player::jetpack::Jetpacks,
    preferences::{LocalLanguage, Preferences},
    session::{
        LocalPlayer, Players, Role, SnapshotEpoch,
        types::{HexId, PlayerId},
    },
    shop::{Inventory, PurchaseFeedback, PurchaseKind},
    vehicles::fleet::VehicleKind,
};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{FocusCause, InputFocus, tab_navigation::TabIndex},
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, TextInput},
};
use std::collections::VecDeque;
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(131, 57, 38);

#[derive(Component)]
struct PanelRoot;
#[derive(Component)]
struct TeleportField;
#[derive(Component, Clone, Copy)]
enum Action {
    Send(Request),
    Teleport,
    AskReset,
    CancelReset,
    ConfirmReset,
}
#[derive(Clone, Debug)]
enum Intent {
    Request(Request),
    Teleport(String),
    AskReset,
    CancelReset,
    ConfirmReset,
}
#[derive(Resource, Default)]
struct UiQueue(VecDeque<Intent>);
#[derive(Resource, Default)]
struct Panel {
    lang: LocalLanguage,
    role: Role,
    actor: PlayerId,
    snapshot: Option<Snapshot>,
    epoch: u64,
    connected_guest: bool,
    field: u32,
    field_count: usize,
    unlocked_tools: usize,
    scanner: usize,
    jetpack: bool,
    research: usize,
    unlimited: bool,
    reset_supported: bool,
    reset_confirm: bool,
    status: Option<String>,
    last_receipt: Option<sandbox::Receipt>,
    purchase_signature: Option<(u32, Option<String>)>,
    dirty: bool,
    mounted: bool,
}
impl Panel {
    fn host(&self) -> bool {
        self.role != Role::Guest
    }
    fn permission(&self, p: Permission) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| self.host() || s.guest.allows(p))
    }
}
pub fn available(world: &World) -> bool {
    if !sandbox::active(world)
        || world
            .get_resource::<NetRequests>()
            .is_none_or(|r| !r.0.is_empty())
    {
        return false;
    }
    match (
        world.get_resource::<Role>(),
        world.get_resource::<NetStatus>(),
    ) {
        (Some(Role::Solo), Some(NetStatus::Offline))
        | (Some(Role::Host), Some(NetStatus::Waiting | NetStatus::Connected))
        | (Some(Role::Guest), Some(NetStatus::Connected)) => true,
        _ => false,
    }
}
pub fn mount(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        PanelRoot,
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(10.),
            ..default()
        },
    ));
}
pub fn install(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<UiQueue>()
        .add_observer(activate)
        .add_systems(Update, (process, refresh, render).chain());
}
fn row() -> Node {
    Node {
        width: percent(100.),
        min_width: px(0.),
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(7.),
        row_gap: px(6.),
        ..default()
    }
}
fn card() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(7.),
            padding: px(12.).all(),
            border: px(1.).all(),
            border_radius: BorderRadius::all(px(7.)),
            ..default()
        },
        BackgroundColor(PAPER),
        BorderColor::all(INK),
    )
}
fn text(p: &mut ChildSpawnerCommands, s: impl Into<String>, role: TypeRole) {
    theme::label_color(p, s, role, INK)
}
fn button(
    p: &mut ChildSpawnerCommands,
    name: &str,
    a: Action,
    key: &str,
    off: bool,
    primary: bool,
    desired: Option<&str>,
    out: &mut Option<Entity>,
) {
    let style = if primary {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Secondary
    };
    let label = format!("sandbox:{key}");
    let mut e = p.spawn((
        Button,
        TabIndex(0),
        WidgetKey(label.clone()),
        a,
        theme::button_node(style),
    ));
    if off {
        e.insert(InteractionDisabled);
    }
    if !off && desired == Some(label.as_str()) {
        *out = Some(e.id())
    }
    e.with_children(|c| theme::button_content(c, name, None, style));
}
fn permission_label(p: Permission, l: LocalLanguage) -> &'static str {
    match p {
        Permission::Vehicle => l.text("Fahrzeuge platzieren / kaufen", "Place / buy vehicles"),
        Permission::Teleport => l.text("Selbst teleportieren", "Teleport self"),
        Permission::Weather => l.text("Gemeinsames Wetter wählen", "Select shared weather"),
        Permission::Daylight => l.text("Gemeinsame Tagesphase wählen", "Select shared daylight"),
        Permission::Melt => l.text("Schmelzprobe vor sich", "Melt sample ahead"),
    }
}
fn vehicle_label(kind: VehicleKind, l: LocalLanguage) -> &'static str {
    match kind {
        VehicleKind::GKlasse => l.text("Geländewagen", "Off-roader"),
        VehicleKind::Unimog => l.text("Unimog", "Unimog"),
        VehicleKind::Cessna => l.text("Buschflugzeug", "Bush plane"),
        VehicleKind::Hovercraft => l.text("Hovercraft", "Hovercraft"),
        VehicleKind::Raumschiff => l.text("Raumschiff", "Spacecraft"),
    }
}
fn weather_label(choice: WeatherChoice, l: LocalLanguage) -> &'static str {
    match choice {
        WeatherChoice::Auto => l.text("Automatisch", "Auto"),
        WeatherChoice::Clear => l.text("Klar", "Clear"),
        WeatherChoice::Snow => l.text("Schnee", "Snow"),
        WeatherChoice::Sleet => l.text("Eisregen", "Sleet"),
        WeatherChoice::Fog => l.text("Nebel", "Fog"),
        WeatherChoice::Storm => l.text("Sturm", "Storm"),
    }
}
fn day_label(phase: Option<DayPhase>, l: LocalLanguage) -> &'static str {
    match phase {
        None => l.text("Automatisch", "Auto"),
        Some(DayPhase::Midnight) => l.text("Mitternacht", "Midnight"),
        Some(DayPhase::Dawn) => l.text("Morgen", "Dawn"),
        Some(DayPhase::Noon) => l.text("Mittag", "Noon"),
        Some(DayPhase::Dusk) => l.text("Abend", "Dusk"),
    }
}
fn refusal(reason: Rejection, l: LocalLanguage) -> &'static str {
    match reason {
        Rejection::NotPermitted => l.text("Nicht freigegeben", "Not permitted"),
        Rejection::Stale => l.text("Welt/Freigabe geändert", "World/permission changed"),
        Rejection::Busy => l.text("Kurz warten", "Wait a moment"),
        Rejection::InvalidTarget => l.text("Ungültiges Ziel", "Invalid target"),
        Rejection::Unsupported => l.text(
            "Nicht in diesem Profil verfügbar",
            "Unavailable in this profile",
        ),
        Rejection::Obstructed => l.text(
            "Ziel blockiert / im Wasser / unsicher",
            "Target obstructed / submerged / unsafe",
        ),
        Rejection::Limit => l.text("Sicherheitsgrenze erreicht", "Safety limit reached"),
    }
}
fn receipt_text(
    r: sandbox::Receipt,
    purchase: Option<&(u32, Option<String>)>,
    l: LocalLanguage,
) -> String {
    match r.kind {
        Err(e) => refusal(e, l).into(),
        Ok(ReceiptKind::VehicleQueued) => match purchase.filter(|x| x.0 == r.seq) {
            Some((_, None)) => l
                .text(
                    "Fahrzeug bestätigt · Sandbox: Abbuchung 0,00",
                    "Vehicle confirmed · Sandbox: charged 0.00",
                )
                .into(),
            Some((_, Some(e))) => format!(
                "{}: {e}",
                l.text("Stellplatz/Kauf abgewiesen", "Parking/purchase rejected")
            ),
            None => l
                .text(
                    "Fahrzeuganforderung beim bestehenden Kaufpfad.",
                    "Vehicle request sent to the existing purchase path.",
                )
                .into(),
        },
        Ok(ReceiptKind::Teleport) => l
            .text(
                "Sicherer Bodenpunkt bestätigt.",
                "Safe terrain destination confirmed.",
            )
            .into(),
        Ok(ReceiptKind::Permissions) => l
            .text("Gastfreigabe bestätigt.", "Guest permission confirmed.")
            .into(),
        Ok(ReceiptKind::Weather) => l
            .text("Gemeinsames Wetter bestätigt.", "Shared weather confirmed.")
            .into(),
        Ok(ReceiptKind::Daylight) => l
            .text(
                "Gemeinsame Tagesphase bestätigt.",
                "Shared daylight confirmed.",
            )
            .into(),
        Ok(ReceiptKind::MeltQueued) => l
            .text(
                "Schmelzprobe an echte Eisabrechnung übergeben.",
                "Sample submitted to actual ice processing.",
            )
            .into(),
        Ok(ReceiptKind::ResetQueued) => l
            .text(
                "Neue Testwelt beim Sitzungsbesitzer angefordert.",
                "New test world requested from the session owner.",
            )
            .into(),
    }
}
fn activate(
    event: On<Activate>,
    actions: Query<&Action, Without<InteractionDisabled>>,
    roots: Query<(), With<PanelRoot>>,
    field: Query<&EditableText, With<TeleportField>>,
    mut q: ResMut<UiQueue>,
    mut signals: Option<ResMut<UiSignals>>,
    input: Option<Res<InputMode>>,
) {
    if roots.is_empty() || input.as_deref() != Some(&InputMode::Menu) || q.0.len() >= 8 {
        return;
    }
    let Ok(a) = actions.get(event.entity) else {
        return;
    };
    let intent = match *a {
        Action::Send(r) => Intent::Request(r),
        Action::Teleport => {
            let Ok(t) = field.single() else { return };
            Intent::Teleport(t.value().to_string())
        }
        Action::AskReset => Intent::AskReset,
        Action::CancelReset => Intent::CancelReset,
        Action::ConfirmReset => Intent::ConfirmReset,
    };
    q.0.push_back(intent);
    if let Some(s) = signals.as_mut() {
        s.emit(UiSignal::Activate)
    }
}
fn mounted(world: &mut World) -> bool {
    world
        .query_filtered::<Entity, With<PanelRoot>>()
        .iter(world)
        .next()
        .is_some()
}
fn process(world: &mut World) {
    let events = std::mem::take(&mut world.resource_mut::<UiQueue>().0);
    if !mounted(world)
        || world.get_resource::<InputMode>() != Some(&InputMode::Menu)
        || !available(world)
    {
        return;
    }
    for action in events {
        let l = world.resource::<Panel>().lang;
        let result = match action {
            Intent::Request(r) => {
                sandbox::command(world, r).and_then(|c| sandbox::queue_local(world, c))
            }
            Intent::Teleport(s) => {
                let t = s.trim();
                let parsed =
                    (!t.is_empty() && t.len() <= 10 && t.bytes().all(|b| b.is_ascii_digit()))
                        .then(|| t.parse::<u32>().ok())
                        .flatten();
                parsed
                    .ok_or_else(|| {
                        l.text(
                            "Gültige ganze Feldnummer eingeben",
                            "Enter a valid integer field number",
                        )
                        .to_owned()
                    })
                    .and_then(|id| sandbox::command(world, Request::Teleport { field: HexId(id) }))
                    .and_then(|c| sandbox::queue_local(world, c))
            }
            Intent::AskReset => {
                let mut m = world.resource_mut::<Panel>();
                m.reset_confirm = m.host() && m.reset_supported;
                m.dirty = true;
                continue;
            }
            Intent::CancelReset => {
                let mut m = world.resource_mut::<Panel>();
                m.reset_confirm = false;
                m.dirty = true;
                continue;
            }
            Intent::ConfirmReset => {
                // Both deliberate clicks refer to the displayed actual
                // world/epoch and host role, not a stale pre-rejoin panel.
                let current={
                    let m=world.resource::<Panel>();
                    m.reset_confirm&&m.host()&&m.reset_supported
                        && world.contains_resource::<ResetCapability>()
                        &&world.get_resource::<Role>()==Some(&m.role)
                        &&world.get_resource::<SnapshotEpoch>().map(|e|e.0)==Some(m.epoch)
                        &&m.snapshot.as_ref().is_some_and(|s|
                            world.get_resource::<crate::session::mode::ModeRecord>().is_some_and(|r|r.id()==s.world_id))
                };
                world.resource_mut::<Panel>().reset_confirm = false;
                if !current{continue}
                sandbox::command(world, Request::Reset).and_then(|c| sandbox::queue_local(world, c))
            }
        };
        let solo = world.resource::<Role>() == &Role::Solo;
        let mut m = world.resource_mut::<Panel>();
        m.status = Some(match result {
            Ok(()) if solo => l
                .text(
                    "Vorgemerkt · Spiel fortsetzen, um auszuführen.",
                    "Queued · resume play to execute.",
                )
                .into(),
            Ok(()) => l
                .text(
                    "Host-Anfrage gesendet · warte auf Quittung.",
                    "Host request sent · waiting for confirmation.",
                )
                .into(),
            Err(e) => e,
        });
        m.dirty = true;
    }
}
fn refresh(world: &mut World) {
    let open = mounted(world);
    let lang = world
        .get_resource::<Preferences>()
        .map_or(LocalLanguage::De, |p| p.language);
    if !open {
        let mut m = world.resource_mut::<Panel>();
        if m.mounted {
            *m = Panel { lang, ..default() };
        }
        return;
    }
    let snapshot = if available(world) {
        world
            .get_resource::<SandboxReplica>()
            .and_then(|s| s.0.clone())
    } else {
        None
    };
    let role = world.get_resource::<Role>().copied().unwrap_or_default();
    let actor = world
        .get_resource::<LocalPlayer>()
        .map_or(PlayerId::HOST, |p| p.0);
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |x| x.0);
    let connected = world
        .get_resource::<Players>()
        .and_then(|p| p.get(PlayerId::GUEST))
        .is_some_and(|p| p.connected);
    let (field, count) = world.get_resource::<PlanetGrid>().map_or((0, 0), |g| {
        let position = world
            .get_resource::<Players>()
            .and_then(|p| p.get(actor))
            .map(|p| p.pose.pos);
        (position.map_or(0, |pos| g.hex_at(pos).0), g.len())
    });
    let tools = world
        .get_resource::<Inventory>()
        .map_or(0, |i| i.tools.len());
    let scanner = world
        .get_resource::<Inventory>()
        .map_or(0, crate::ui::ice_scanner::level);
    let jetpack = world.get_resource::<Jetpacks>().is_some_and(|j| j.unlocked);
    let research = world.get_resource::<ResearchState>().map_or(0, |s| {
        crate::economy::research::all_nodes()
            .filter(|n| s.owns(*n))
            .count()
    });
    let unlimited = world
        .get_resource::<Ledger>()
        .is_some_and(Ledger::sandbox_unlimited);
    let reset_supported = world.contains_resource::<ResetCapability>();
    let purchase=world.get_resource::<PurchaseFeedback>().and_then(|p|p.0.get(&actor))
        .filter(|p|matches!(&p.kind,PurchaseKind::Buy(item) if item.category==crate::session::types::Category::Fahrzeug))
        .map(|p|(p.seq,p.reason.clone()));
    let receipt = snapshot.as_ref().and_then(|s| s.receipt(actor));
    let mut m = world.resource_mut::<Panel>();
    let changed = !m.mounted
        || m.lang != lang
        || m.role != role
        || m.actor != actor
        || m.epoch != epoch
        || m.snapshot != snapshot
        || m.connected_guest != connected
        || m.field_count != count
        || m.unlocked_tools != tools
        || m.scanner != scanner
        || m.jetpack != jetpack
        || m.research != research
        || m.unlimited != unlimited
        || m.reset_supported != reset_supported
        || m.purchase_signature != purchase;
    if !m.mounted || m.epoch != epoch {
        m.field = field;
        m.status = None;
        m.reset_confirm = false;
        m.last_receipt = receipt;
    }
    if receipt != m.last_receipt || m.purchase_signature != purchase {
        if let Some(r) = receipt {
            m.status = Some(receipt_text(r, purchase.as_ref(), lang));
        }
        m.last_receipt = receipt;
    }
    m.mounted = true;
    m.lang = lang;
    m.role = role;
    m.actor = actor;
    m.epoch = epoch;
    m.snapshot = snapshot;
    m.connected_guest = connected;
    m.field_count = count;
    m.unlocked_tools = tools;
    m.scanner = scanner;
    m.jetpack = jetpack;
    m.research = research;
    m.unlimited = unlimited;
    m.reset_supported = reset_supported;
    m.purchase_signature = purchase;
    if changed {
        m.dirty = true;
    }
}
fn render(
    mut commands: Commands,
    roots: Query<(Entity, Option<&Children>), With<PanelRoot>>,
    mut m: ResMut<Panel>,
    fields: Query<&EditableText, With<TeleportField>>,
    keys: Query<&WidgetKey>,
    focus: Option<ResMut<InputFocus>>,
) {
    if roots.is_empty() {
        return;
    }
    if !m.dirty && !roots.iter().any(|(_, c)| c.is_none_or(|c| c.is_empty())) {
        return;
    }
    m.dirty = false;
    let previous_field = fields
        .single()
        .ok()
        .map(|t| t.value().to_string())
        .unwrap_or_else(|| m.field.to_string());
    let previous_focus = focus
        .as_deref()
        .and_then(InputFocus::get)
        .and_then(|e| keys.get(e).ok())
        .map(|k| k.0.clone())
        .filter(|k| k.starts_with("sandbox:"));
    let desired = if m.reset_confirm {
        Some("sandbox:reset-confirm")
    } else {
        previous_focus
            .as_deref()
            .or(Some("sandbox:vehicle:GKlasse"))
    };
    let mut focus_out = None;
    let l = m.lang;
    for (root, _) in &roots {
        commands.entity(root).despawn_children().with_children(|p|{
            p.spawn(card()).with_children(|c|{
                c.spawn((Node{width:percent(100.),padding:px(9.).all(),border_radius:BorderRadius::all(px(4.)),..default()},BackgroundColor(APRICOT))).with_children(|t|text(t,l.text("SANDBOX · TESTWERKSTATT","SANDBOX · TEST WORKSHOP"),TypeRole::Heading));
                if m.snapshot.is_none(){text(c,l.text("Kein aktives bestätigtes isoliertes Sandbox-Profil.","No active confirmed isolated sandbox profile."),TypeRole::Caption);return}
                text(c,l.text("Getrennte Testwelt ohne Kampagnenerfolge oder offizielle Rekorde. Normales Speichern im Pause-Menü bleibt nutzbar.","Separate test world with no campaign achievements or official records. Ordinary save in the pause menu remains available."),TypeRole::Caption);
                text(c,if m.unlimited{l.text("Unbegrenztes Budget · bestätigte Käufe: 0 Belastung","Unlimited budget · confirmed purchases: zero debit")}else{l.text("Sandbox-Budget wartet auf bestätigten Hostzustand.","Sandbox budget awaiting confirmed authority.")},TypeRole::Body);
                text(c,format!("{} {} · {} {} · {} {} · {} {}",l.text("Katalog","Catalog"),m.unlocked_tools,l.text("Scanner","Scanner"),m.scanner,l.text("Forschung","Research"),m.research,l.text("Jetpack","Jetpack"),if m.jetpack{l.text("frei","unlocked")}else{l.text("gesperrt","locked")}),TypeRole::Metric);
                if !m.host(){text(c,l.text("Gast: nur vom Host ausdrücklich freigegebene Werkzeuge.","Guest: only tools explicitly permitted by the host."),TypeRole::Caption);}
            });
            if m.snapshot.is_none(){return}
            p.spawn(card()).with_children(|c|{
                text(c,l.text("FAHRZEUGE · ECHTER STELLPLATZ","VEHICLES · ACTUAL PARKING SPACE"),TypeRole::Overline);
                c.spawn(row()).with_children(|r|{
                    for kind in [VehicleKind::GKlasse,VehicleKind::Cessna,VehicleKind::Unimog,VehicleKind::Hovercraft,VehicleKind::Raumschiff]{
                        button(r,vehicle_label(kind,l),Action::Send(Request::PlaceVehicle{kind}),&format!("vehicle:{kind:?}"),!m.permission(Permission::Vehicle),false,desired,&mut focus_out);
                    }
                });
                text(c,l.text("Der normale Fahrzeugkauf sucht einen sicheren freien Stellplatz, nicht eine frei erfundene Position.","The ordinary vehicle purchase finds safe free parking, not an arbitrary position."),TypeRole::Caption);
            });
            p.spawn(card()).with_children(|c|{
                text(c,l.text("TELEPORT · NUR EIGENER SPIELER","TELEPORT · YOUR PLAYER ONLY"),TypeRole::Overline);
                text(c,format!("{} 0…{}",l.text("Feld-ID","Field ID"),m.field_count.saturating_sub(1)),TypeRole::Caption);
                c.spawn(row()).with_children(|r|{
                    let key="sandbox:field";
                    let mut e=r.spawn((TeleportField,TextInput,EditableText{max_characters:Some(10),..EditableText::new(&previous_field)},
                        TextCursorStyle::default(),TextFont::from_font_size(17.),TextColor(INK),TypeRole::Metric,WidgetKey(key.into()),TabIndex(0),
                        Node{min_width:px(100.),min_height:px(40.),padding:px(7.).all(),border:px(2.).all(),border_radius:BorderRadius::all(px(5.)),..default()},BackgroundColor(MINT),BorderColor::all(INK)));
                    if !m.permission(Permission::Teleport){e.insert(InteractionDisabled);}
                    else if desired==Some(key){focus_out=Some(e.id());}
                    button(r,l.text("Sicheren Bodenpunkt suchen","Find safe terrain point"),Action::Teleport,"teleport",!m.permission(Permission::Teleport),true,desired,&mut focus_out);
                });
                text(c,l.text("Keine Fahrzeuge, Wasser, reservierte Basis oder Hindernisse. Vorher aussteigen.","No vehicles, water, reserved station or obstructions. Exit vehicle first."),TypeRole::Caption);
            });
            p.spawn(card()).with_children(|c|{
                text(c,l.text("WETTER · GEMEINSAME 60-S-PROBE","WEATHER · SHARED 60-S SAMPLE"),TypeRole::Overline);
                c.spawn(row()).with_children(|r|{
                    for choice in [WeatherChoice::Auto,WeatherChoice::Clear,WeatherChoice::Snow,WeatherChoice::Sleet,WeatherChoice::Fog,WeatherChoice::Storm]{
                        button(r,weather_label(choice,l),Action::Send(Request::Weather{choice}),&format!("weather:{choice:?}"),!m.permission(Permission::Weather),false,desired,&mut focus_out);
                    }
                });
                if let Some(w)=m.snapshot.as_ref().and_then(|s|s.weather){
                    text(c,format!("{} {:?} · {} {}",l.text("Bestätigte Front","Confirmed front"),w.preset,l.text("End-Tick","End tick"),w.end_tick),TypeRole::Caption);
                }
                text(c,l.text("TAGESPHASE · BESTEHENDE SPIELUHR","DAYLIGHT · EXISTING GAME CLOCK"),TypeRole::Overline);
                c.spawn(row()).with_children(|r|{
                    for phase in [None,Some(DayPhase::Midnight),Some(DayPhase::Dawn),Some(DayPhase::Noon),Some(DayPhase::Dusk)]{
                        button(r,day_label(phase,l),Action::Send(Request::Daylight{phase}),&format!("day:{phase:?}"),!m.permission(Permission::Daylight),false,desired,&mut focus_out);
                    }
                });
            });
            p.spawn(card()).with_children(|c|{
                text(c,l.text("EIS-SCHMELZPROBE · LOKALER BODEN","ICE MELT SAMPLE · LOCAL TERRAIN"),TypeRole::Overline);
                c.spawn(row()).with_children(|r|{
                    button(r,l.text("Kleine Probe vor dir","Small sample ahead"),Action::Send(Request::Melt{size:SampleSize::Small}),"melt-small",!m.permission(Permission::Melt),false,desired,&mut focus_out);
                    button(r,l.text("Größere Probe vor dir","Larger sample ahead"),Action::Send(Request::Melt{size:SampleSize::Large}),"melt-large",!m.permission(Permission::Melt),false,desired,&mut focus_out);
                });
                text(c,l.text("Echte lokale Eisberechnung; begrenzte Umweltprobe, keine frei erfundenen Erträge.","Actual local ice processing; bounded environmental sample, no invented earnings."),TypeRole::Caption);
            });
            if m.host(){
                p.spawn(card()).with_children(|c|{
                    text(c,l.text("GASTRECHTE · ZUERST GESPERRT","GUEST RIGHTS · DENIED BY DEFAULT"),TypeRole::Overline);
                    for permission in Permission::ALL{
                        let granted=m.snapshot.as_ref().is_some_and(|s|s.guest.allows(permission));
                        c.spawn(row()).with_children(|r|{
                            text(r,permission_label(permission,l),TypeRole::Body);
                            button(r,if granted{l.text("Entziehen","Revoke")}else{l.text("Erlauben","Grant")},Action::Send(Request::PermitGuest{permission,allowed:!granted}),&format!("permit:{permission:?}"),!m.connected_guest,granted,desired,&mut focus_out);
                        });
                    }
                    if !m.connected_guest{text(c,l.text("Kein verbundener Gast. Neue Gäste erhalten keine alten Freigaben.","No connected guest. New guests do not inherit old permissions."),TypeRole::Caption);}
                });
                p.spawn(card()).with_children(|c|{
                    text(c,l.text("TESTWELT ZURÜCKSETZEN","RESET TEST WORLD"),TypeRole::Overline);
                    if !m.reset_supported{
                        text(c,l.text("Reset nur für den verifizierten Besitzer einer isolierten Testwelt.","Reset requires the verified owner of an isolated test world."),TypeRole::Caption);
                    }
                    if m.reset_confirm{
                        theme::label_color(c,if m.role==Role::Host{
                            l.text("Neue Testwelt mit denselben Regeln und neuer Einladung starten? Der Gast wird getrennt und muss die alte Runde verlassen, die neue Einladung eingeben und die Regeln bestätigen. Ungespeicherte Änderungen gehen verloren; warte vorher auf die Speicherbestätigung. Der bisher gespeicherte Stand bleibt erhalten.",
                                "Start a new test world with the same rules and a new invitation? The guest will disconnect and must leave the old game, enter the new invitation and confirm its rules. Unsaved changes will be lost; wait for save confirmation first. The previous saved game remains available.")
                        }else{
                            l.text("Neue Testwelt aus denselben Regeln starten? Nicht gespeicherte Änderungen gehen verloren. Warte vorher auf die Speicherbestätigung. Der bisher gespeicherte Stand bleibt erhalten.",
                                "Start a new test world from the same rules? Unsaved changes will be lost. Wait for save confirmation first. The previous saved game remains available.")
                        },TypeRole::Body,RUST);
                        c.spawn(row()).with_children(|r|{
                            button(r,if m.role==Role::Host{l.text("Gast trennen und neu starten","Disconnect guest and restart")}else{l.text("Neue Testwelt bestätigen","Confirm new test world")},Action::ConfirmReset,"reset-confirm",!m.reset_supported,true,desired,&mut focus_out);
                            button(r,l.text("Abbrechen","Cancel"),Action::CancelReset,"reset-cancel",false,false,desired,&mut focus_out);
                        });
                    }else{
                        button(c,l.text("Neue Testwelt vorbereiten","Prepare fresh test world"),Action::AskReset,"reset",!m.reset_supported,false,desired,&mut focus_out);
                    }
                });
            }
            if let Some(status)=&m.status{p.spawn(card()).with_children(|c|text(c,status,TypeRole::Body));}
        });
    }
    if let Some(mut f) = focus
        && let Some(target) = focus_out
    {
        f.set(target, FocusCause::Navigated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e162_native_typed_permission_action_and_disabled_button() {
        let mut a = App::new();
        a.init_resource::<UiQueue>()
            .init_resource::<UiSignals>()
            .insert_resource(InputMode::Menu)
            .add_observer(activate);
        a.world_mut().spawn(PanelRoot);
        let action = a
            .world_mut()
            .spawn((
                Button,
                Action::Send(Request::PermitGuest {
                    permission: Permission::Teleport,
                    allowed: true,
                }),
            ))
            .id();
        let disabled = a
            .world_mut()
            .spawn((
                Button,
                InteractionDisabled,
                Action::Send(Request::Melt {
                    size: SampleSize::Small,
                }),
            ))
            .id();
        a.world_mut().trigger(Activate { entity: action });
        a.world_mut().trigger(Activate { entity: disabled });
        let mut q = a.world_mut().resource_mut::<UiQueue>();
        assert_eq!(q.0.len(), 1);
        assert!(matches!(
            q.0.pop_front(),
            Some(Intent::Request(Request::PermitGuest {
                permission: Permission::Teleport,
                allowed: true
            }))
        ));
        // The native observer only creates a typed intent. Actual host
        // permission/lease checks occur in sandbox::command and the host.
    }
}
