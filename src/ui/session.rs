//! Hauptmenü, Pausen- und Verbindungsmenü, Startargumente.
//!
//! Die Menüs werden aus [`View`] neu aufgebaut, sobald sich daran etwas ändert.
//! Eingaben liegen in [`Inputs`] und überstehen Neuaufbau, Fehler und Runden.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{
        AutoFocus, FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    prelude::*,
    text::{EditableText, TextCursorStyle, TextEdit},
    ui::{InteractionDisabled, ScrollPosition, UiGlobalTransform},
    ui_widgets::{Activate, Button, ScrollArea, TextInput},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    balancing::Balancing,
    input::InputMode,
    menu::{
        home,
        freeplay_world::{FreeplayEditor,EditorIntent,EditorOutcome},
        options::{self, Setting},
        navigation::{HomePage, WorldChoice, WorldEntry, WorldListMetadata},
        world_titles::{self,PendingTitle,Titles},
        theme::{self, ButtonStyle, Entrance, StyledField, TypeRole},
        widgets::{self, ResponsiveGroup, ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    net::{
        sync::{HostInfo, NetRequest, NetRequests, NetStatus},
        tunnel::{Tunnel, TunnelStatus, hide_window},
    },
    palette,
    playtest_report::{self, ReportControl, ReportOutcome},
    preferences::Preferences,
    save::SaveNotice,
    session::{GameState, Role, SimSet, FrozenCampaignProfile, begin_session, types::PlayerId},
};

use super::production::{self, ProductionSelection, Scope};
use super::research::{self, ResearchArt, ResearchDisplay, ResearchPage};
use crate::input::gamepad::{
    BindingOffer, ControlAction, ControllerCapture, ControllerContext, ControllerFrame,
    ControllerSettingsOpen, GamepadConfig, PadStyle,
};
use crate::studio::bindings::model::Alternative;

/// Vorgeschlagener lokaler Port. 0 nimmt einen freien.
const DEFAULT_PORT: u16 = 7777;
/// Ersatz für Startargumente, gleiche Schreibweise.
const START_VARIABLE: &str = "EISPLANET_START";

const SHADE: Color = Color::srgba(0.013, 0.035, 0.055, 0.40);
const DIM: Color = theme::MUTED;
const WARNING: Color = theme::DANGER;

const TUNNEL_HELP: &str = "Online spielen: Einmalig im Terminal \
    \"winget install Cloudflare.cloudflared\" ausführen, dann hier den Tunnel starten. \
    Adresse und Code nur privat an deinen Mitspieler schicken. \
    Die Adresse gilt nur bis zum Beenden des Tunnels.";
const JOIN_HELP: &str = "Der Host schickt dir Adresse und Code. Einfügen mit Strg+V, \
    beides zusammen verteilt sich auf die Felder.";
const KEYS_HELP: &str = "WASD laufen und fahren · Shift sprinten · Maus umsehen · \
    Linke Maustaste Werkzeug · Mausrad oder 1-9 Werkzeug wählen\n\
    E ein-/aussteigen · B Shop · M Karte · G Bauort bestätigen · X Bau abbrechen · \
    H Roboter oder Helfer zuweisen\n\
    Im Fahrzeug: Leertaste Auftaugerät · R/F steigen/sinken · Q Flug- oder Schwebemodus";

/// Order local presentation after the standard round-entry input/menu setup.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SessionEnterSet;

pub struct SessionMenuPlugin;

impl Plugin for SessionMenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        app.init_resource::<Inputs>()
            .init_resource::<MenuState>()
            .init_resource::<crate::net::mode_sync::InteractiveJoinReview>()
            .init_resource::<UiSignals>()
            .init_resource::<HostTunnel>()
            .init_resource::<cozy::Art>()
            .add_systems(Startup, cozy::load_art)
            .add_observer(on_activate)
            .add_systems(
                OnEnter(GameState::Menu),
                (enter_menu, refresh_save_header).chain(),
            )
            .add_systems(OnEnter(GameState::Playing), enter_round.in_set(SessionEnterSet))
            .add_systems(OnExit(GameState::Playing), leave_round)
            .add_systems(First, remember_mode)
            .add_systems(
                FixedUpdate,
                auto_save
                    .after(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                (
                    apply_start_args,
                    toggle_pause,
                    sync_report_modal,
                    follow_status,
                    (read_fields, controller_menu, receive_binding_capture, paste).chain(),
                    finish_copy,
                    submit_with_enter,
                    run_commands,
                    sync_mode_editor,
                    poll_pending_title,
                    publish_binding_capture,
                    publish_settings_preview.before(crate::audio::events::AudioSet::Mix),
                    (
                        log_invite,
                        refresh_research_view,
                        refresh_live_balance_view,
                        refresh_sandbox_view,
                        rebuild,
                        research::refresh_wallet,
                    )
                        .chain(),
                    production::refresh_page,
                    cozy::decorate_new_books,
                    restore_focus,
                    update_availability,
                )
                    .chain(),
            )
            .add_systems(PostUpdate,(
                free_cursor,
                navigate_settings_sections.after(bevy::ui::UiSystems::Layout).before(cozy::paint_buttons),
            ))
            .add_systems(Last, stop_tunnel_on_exit);
        cozy::register_painters(app);
    }
}

// ------------------------------------------------------------------- Zustand

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Port,
    Address,
    Code,
    Seed,
    WorldTitle,
}

#[derive(Resource, Clone, Debug)]
struct Inputs {
    port: String,
    address: String,
    code: String,
    seed: String,
    title: String,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT.to_string(),
            address: String::new(),
            code: String::new(),
            seed: String::new(),
            title: String::new(),
        }
    }
}

impl Inputs {
    fn get(&self, field: Field) -> &str {
        match field {
            Field::Port => &self.port,
            Field::Address => &self.address,
            Field::Code => &self.code,
            Field::Seed => &self.seed,
            Field::WorldTitle => &self.title,
        }
    }

    fn get_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Port => &mut self.port,
            Field::Address => &mut self.address,
            Field::Code => &mut self.code,
            Field::Seed => &mut self.seed,
            Field::WorldTitle => &mut self.title,
        }
    }

    fn port(&self) -> Result<u16, String> {
        let port = match self.port.trim() {
            "" => 0,
            text => text
                .parse()
                .map_err(|_| "Der Port muss eine Zahl von 0 bis 65535 sein.".to_string())?,
        };
        Ok(port)
    }

    fn seed(&self) -> Result<Option<u64>, String> {
        let text = self.seed.trim();
        if text.is_empty() { return Ok(None); }
        text.parse().map(Some).map_err(|_| "Seed must be an unsigned 64-bit integer".into())
    }

    fn host(&self) -> Result<NetRequest, String> {
        Ok(NetRequest::Host { port: self.port()? })
    }

    fn join(&self) -> Result<NetRequest, String> {
        let address = self.address.trim().to_string();
        if address.is_empty() || self.code.trim().is_empty() {
            return Err("Bitte Adresse und Code des Hosts eingeben.".into());
        }
        let code = crate::net::transport::check_join_input(&address, &self.code)?;
        Ok(NetRequest::Join { address, code })
    }
}

/// Knöpfe und ihre Wirkung.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    Solo,
    CampaignSolo,CampaignHost,FreeplaySolo,FreeplayHost,SandboxSolo,SandboxHost,
    WorldProfile,LoadModeSolo(crate::save::ModeSlot),LoadModeHost(crate::save::ModeSlot),
    OpenSolo,
    OpenCoop,
    OpenCreate,
    SelectWorld(WorldChoice),
    RenameWorld(crate::save::ModeSlot),
    ApplyWorldTitle,
    Gallery,
    OpenHost,
    OpenJoin,
    AdvancedHost,
    ToggleTunnelHelp,
    Host,
    Join,
    JoinRulesPage(u64,i8),
    AcceptJoinRules(u64),
    Save,
    LoadSolo,
    LoadHost,
    Options,
    SettingsCategory(options::Category),
    Bindings,
    BindCapture(ControlAction, Alternative),
    BindClear(ControlAction, Alternative),
    BindReset,
    BindAccept,
    BindCancel,
    Production,
    Research,
    SandboxTools,
    Report,
    Change(Setting, i8),
    Preview(Setting),
    SaveNow,
    LeaveNow,
    Back,
    ApplyOptions,
    Retry,
    Leave,
    Quit,
    Resume,
    NewInvite,
    TunnelStart,
    TunnelStop,
    CopyAddress,
    CopyCode,
    CopyBoth,
}

type Pasted = Arc<Mutex<Option<Result<String, String>>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum BindingPage {
    List,
    Listening(ControlAction, Alternative),
    Confirm(BindingOffer),
}

#[derive(Resource, Default)]
struct MenuState {
    page: HomePage,
    advanced_host: bool,
    tunnel_help: bool,
    invite_on_entry: bool,
    modal: Modal,
    focus_target: Option<String>,
    save_preview: Option<String>,
    save_problem: Option<String>,
    mode_slots:Vec<WorldEntry>,
    selected_world:Option<WorldChoice>,
    world_titles:Titles,
    rename_target:Option<(crate::save::ModeSlot,Option<String>)>,
    pending_title:Option<PendingTitle>,
    legacy_modified:Option<SystemTime>,
    slot_problem:Option<String>,
    editor_return_focus:Option<MenuAction>,
    editor_host_port:Option<u16>,
    join_review_token:Option<u64>,join_review_page:usize,
    options_before: Option<Preferences>,
    settings_category:options::Category,
    settings_jump:Option<(options::Category,bool)>,
    /// Mapping edits are isolated from the active input scheme until the
    /// existing settings Apply successfully writes the local profile.
    controller_draft: Option<GamepadConfig>,
    binding_page: Option<BindingPage>,
    binding_message: Option<String>,
    /// Modus am Ende des vorigen Frames. So öffnet das Escape, das einen Shop
    /// oder die Karte schließt, nicht zusätzlich das Pausenmenü.
    previous: InputMode,
    commands: Vec<MenuAction>,
    /// Rückmeldung zur letzten Eingabe
    notice: Option<String>,
    /// Zuletzt versucht: Hosten oder Beitreten
    last_attempt: Option<MenuAction>,
    /// Wegen eines Verbindungsabbruchs von selbst geöffnet
    opened_by_loss: bool,
    // Cleared on actual Menu entry, not Playing's exit: Bevy 0.20 also
    // executes OnExit/OnEnter on set(Playing) while already Playing.
    round_ui_active: bool,
    paste: Option<(Field, Pasted)>,
    copy_pending: Option<Pasted>,
    /// Mit `--host` gestartet: Einladungscode ins Log schreiben
    log_code: bool,
    auto_save: Option<(PathBuf, u32)>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    #[default]
    None,
    Settings,
    RenameWorld,
    ConfirmSave,
    ConfirmLeave,
    Production,
    Research,
    SandboxTools,
    Report,
    WorldEditor,
    Gallery,
}

fn action_key(action: MenuAction) -> String {
    format!("menu:{action:?}")
}
fn field_key(field: Field) -> String {
    format!("field:{field:?}")
}

fn refresh_save_header(world: &mut World) {
    finish_pending_title(world,true);
    let legacy_path = crate::save::default_path();
    let legacy_modified = legacy_path.as_ref().ok().and_then(|path| std::fs::metadata(path).ok()).and_then(|m| m.modified().ok());
    let preview = legacy_path.and_then(|path| crate::save::preview_header(&path));
    let ctx=crate::test_world::for_world(world).clone();
    let entries=crate::save::mode_slots(&ctx).map(|slots| slots.into_iter().map(|slot| {
        let path=slot.path(&ctx).ok();
        let modified=path.as_ref().and_then(|p|std::fs::metadata(p).ok()).and_then(|m|m.modified().ok());
        let available=path.as_ref().is_some_and(|p|crate::save::preview_header_with_context(p,&ctx).is_ok_and(|v|v.is_some()));
        WorldEntry{slot,modified,available}
    }).collect::<Vec<_>>());
    let mut state = world.resource_mut::<MenuState>();
    match entries { Ok(entries)=>{state.world_titles.refresh(&ctx,&entries);state.mode_slots=entries;state.slot_problem=None;},Err(e)=>{state.mode_slots.clear();state.slot_problem=Some(e);} }
    state.legacy_modified=legacy_modified;
    match preview {
        Ok(label) => { state.save_preview = label; state.save_problem = None; }
        Err(error) => { state.save_preview = None; state.save_problem = Some(error); }
    }
    if !state.selected_world.is_some_and(|choice| world_available(&state,choice)) {
        state.selected_world=first_world(&state);
    }
}
fn world_available(state:&MenuState,choice:WorldChoice)->bool{
    match choice {WorldChoice::Legacy=>state.save_preview.is_some(),WorldChoice::Explicit(slot)=>state.mode_slots.iter().any(|e|e.slot==slot&&e.available)}
}
fn first_world(state:&MenuState)->Option<WorldChoice>{
    state.mode_slots.iter().find(|e|e.available).map(|e|WorldChoice::Explicit(e.slot)).or_else(||state.save_preview.as_ref().map(|_|WorldChoice::Legacy))
}
fn active_choice(state:&MenuState)->Option<WorldChoice>{
    state.selected_world.filter(|c|world_available(state,*c)).or_else(||first_world(state))
}

/// Tunnel des Hosts. Endet mit der Runde oder dem Spiel.
#[derive(Resource, Default)]
struct HostTunnel(Tunnel);

fn remember_mode(mode: Res<InputMode>, mut state: ResMut<MenuState>) {
    state.previous = *mode;
}

fn enter_menu(mut mode: ResMut<InputMode>, mut state: ResMut<MenuState>, mut production:Option<ResMut<ProductionSelection>>,mut editor:Option<ResMut<FreeplayEditor>>) {
    if let Some(editor)=editor.as_deref_mut(){editor.cancel();editor.take_outcome();}
    state.editor_host_port=None;
    state.editor_return_focus=None;
    if let Some(p)=production.as_deref_mut(){p.0=Scope::Team;}
    state.round_ui_active=false;
    state.rename_target=None;
    // End the old dialog transaction on an intentional Menu boundary. Live
    // preferences remain local; only a deliberate Back cancels them and only
    // Apply persists them. Do not retain a hidden rollback snapshot.
    state.options_before = None;
    state.controller_draft = None;
    state.binding_page = None;
    state.binding_message = None;
    *mode = InputMode::Menu;
    state.page = HomePage::Home;
    state.modal = Modal::None;
    state.focus_target = None;
}
fn enter_round(mut mode: ResMut<InputMode>, role: Res<Role>, mut state: ResMut<MenuState>, mut production:Option<ResMut<ProductionSelection>>,mut editor:Option<ResMut<FreeplayEditor>>) {
    let guest_snapshot_reentry = state.round_ui_active && *role==Role::Guest;
    state.round_ui_active=true;
    let invitation = std::mem::take(&mut state.invite_on_entry) && *role == Role::Host;
    if guest_snapshot_reentry && state.modal!=Modal::None {
        if state.modal == Modal::Production {
            if let Some(p) = production.as_deref_mut() { p.0 = Scope::Team; }
        }
        // A real guest replacement snapshot may re-enter Playing with a new
        // geometry. Keep the conscious local dialog (including its original
        // settings transaction and focus); report privacy has its own epoch
        // lifecycle. An actual Menu visit clears round_ui_active, so entering
        // a different intentionally started round never inherits this modal.
        *mode=InputMode::Menu;
        state.opened_by_loss=false;
        return;
    }
    if let Some(editor)=editor.as_deref_mut(){editor.cancel();editor.take_outcome();}
    state.editor_host_port=None;
    state.editor_return_focus=None;
    if let Some(p)=production.as_deref_mut(){p.0=Scope::Team;}
    *mode = if invitation {
        InputMode::Menu
    } else {
        InputMode::Play
    };
    state.notice = None;
    state.opened_by_loss = false;
    state.modal = Modal::None;
    state.options_before = None;
    state.controller_draft = None;
    state.binding_page = None;
    state.binding_message = None;
    state.page = HomePage::Home;
    if invitation {
        state.focus_target = Some(action_key(MenuAction::CopyBoth));
    }
}

/// Intentional E162 replacement follows the existing invite-on-entry route
/// rather than silently accepting a new host world on a former connection.
pub(crate) fn sandbox_reset_presentation(world:&mut World,host:bool){
    if let Some(mut tunnel)=world.get_resource_mut::<HostTunnel>(){tunnel.0.stop();}
    if let Some(mut state)=world.get_resource_mut::<MenuState>(){
        state.invite_on_entry=host;
        state.modal=Modal::None;
        state.commands.clear();
        state.last_attempt=None;
        state.opened_by_loss=false;
        state.copy_pending=None;
        state.paste=None;
        state.auto_save=None; // old CLI save path must never cross new identity
        state.focus_target=Some(action_key(if host{MenuAction::CopyBoth}else{MenuAction::Resume}));
    }
    if host{world.insert_resource(InputMode::Menu);}
}
fn leave_round(mut tunnel: ResMut<HostTunnel>, mut state: ResMut<MenuState>) {
    tunnel.0.stop();
    state.notice = None;
}

fn stop_tunnel_on_exit(mut exits: MessageReader<AppExit>, mut tunnel: ResMut<HostTunnel>) {
    if exits.read().next().is_some() {
        tunnel.0.stop();
    }
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    controller:Option<Res<ControllerFrame>>,
    game: Res<State<GameState>>,
    mut mode: ResMut<InputMode>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    let pad=controller.as_deref().is_some_and(|f| f.armed &&
        ((*mode==InputMode::Play && state.previous==InputMode::Play
            && matches!(f.context,ControllerContext::Walk|ControllerContext::Build|ControllerContext::OffRoad|
                ControllerContext::WorkTruck|ControllerContext::Hovercraft|ControllerContext::Plane|ControllerContext::Ship)
            && f.pressed(ControlAction::Pause))
         || (*mode==InputMode::Menu && f.context==ControllerContext::Menu && f.pressed(ControlAction::Back))));
    if !(keys.just_pressed(KeyCode::Escape)||pad) || matches!(state.modal,Modal::Report|Modal::WorldEditor) {
        // E187 owns report text editing and Escape; never resume gameplay
        // from the same press that closes its isolated local draft.
        return;
    }
    if state.modal != Modal::None
        || (*game.get() == GameState::Menu && state.page != HomePage::Home)
    {
        if !state.commands.contains(&MenuAction::Back) {
            state.commands.push(MenuAction::Back);
            signals.emit(UiSignal::Back);
        }
        return;
    }
    if *game.get() != GameState::Playing {
        return;
    }
    let next = match (state.previous, *mode) {
        (InputMode::Play, InputMode::Play) => InputMode::Menu,
        (InputMode::Menu, InputMode::Menu) => InputMode::Play,
        _ => return,
    };
    *mode = next;
    signals.emit(if next == InputMode::Play {
        UiSignal::Back
    } else {
        UiSignal::Activate
    });
    state.notice = None;
    state.opened_by_loss = false;
}

fn sync_report_modal(
    mut state: ResMut<MenuState>,
    mut report: Option<ResMut<ReportControl>>,
    prefs: Res<Preferences>,
) {
    if state.modal != Modal::Report {
        return;
    }
    let Some(report) = report.as_deref_mut() else {
        state.modal = Modal::None;
        return;
    };
    if report.requested || report.open {
        return;
    }
    state.modal = Modal::None;
    state.focus_target = Some(action_key(MenuAction::Report));
    let outcome = report.outcome.take();
    state.notice = match outcome {
        Some(ReportOutcome::Saved(name)) => Some(format!(
            "{}: {name} ({})",
            prefs
                .language
                .text("Lokaler Bericht gespeichert", "Local report saved"),
            prefs.language.text(
                "lokale Anwendungsdaten; kein Upload",
                "local app data; no upload"
            )
        )),
        Some(ReportOutcome::Unavailable) => Some(
            prefs
                .language
                .text(
                    "Lokaler Bericht nicht verfügbar: Build-ID oder Ziel fehlt.",
                    "Local report unavailable: build ID or destination missing.",
                )
                .into(),
        ),
        Some(ReportOutcome::Interrupted) => Some(
            prefs
                .language
                .text(
                    "Entwurf nach Zustandswechsel verworfen.",
                    "Draft discarded after session changed.",
                )
                .into(),
        ),
        _ => None,
    };
}

/// Retrying a connection from the automatic loss menu is the only menu
/// action that intentionally keeps its auto-resume ownership. Any other
/// accepted UI action makes that menu a conscious local choice, even if
/// its dialog is closed again before the host's Ready arrives.
fn interrupts_loss_autoresume(action: MenuAction) -> bool {
    !matches!(action, MenuAction::Retry | MenuAction::Join)
}

/// Verliert der Gast den Host, öffnet sich das Menü mit der Ursache.
fn follow_status(
    status: Res<NetStatus>,
    role: Res<Role>,
    game: Res<State<GameState>>,
    mut last: Local<NetStatus>,
    mut mode: ResMut<InputMode>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    // A replacement snapshot with different frozen geometry can perform
    // RoundSetup and reset InputMode without a second NetStatus transition.
    // Keep an existing conscious dialog visible and its unsaved local values
    // intact; an invisible Settings modal must never own the next Escape.
    if *game.get()==GameState::Playing && *role==Role::Guest && state.modal!=Modal::None {
        state.opened_by_loss=false;
        if *mode!=InputMode::Menu {*mode=InputMode::Menu;}
    }
    if *last == *status {
        return;
    }
    *last = status.clone();
    if matches!(*status, NetStatus::Lost(_)) {
        if *game.get() == GameState::Menu && state.page == HomePage::Host {
            state.advanced_host = true;
        }
        signals.emit(UiSignal::ConnectionError);
    }
    if *game.get() != GameState::Playing || *role != Role::Guest {
        return;
    }
    match *status {
        NetStatus::Lost(_) if *mode != InputMode::Menu => {
            *mode = InputMode::Menu;
            state.opened_by_loss = true;
        }
        NetStatus::Connected if state.opened_by_loss => {
            state.opened_by_loss = false;
            // Resume only the menu that was opened automatically by loss.
            // A consciously opened settings/report/confirmation modal owns
            // local input; retain Menu until that owner closes. The report's
            // separate privacy lifecycle can discard on snapshot/status change.
            // Activate can be queued earlier in this same frame, while
            // run_commands follows this status system. Do not hide a dialog
            // which is about to be opened by that already accepted action.
            let deliberate_pending = state.commands.iter().copied().any(|action| {
                interrupts_loss_autoresume(action)
                    && allowed_page_action(state.modal,state.page,*game.get(),action)
            });
            if *mode == InputMode::Menu && state.modal == Modal::None && !deliberate_pending {
                *mode = InputMode::Play;
            }
        }
        _ => {}
    }
}

/// Der Mauszeiger bleibt in Menüs frei, egal was ein Klick sonst auslöst.
fn free_cursor(mode: Res<InputMode>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    if *mode == InputMode::Menu && (cursor.grab_mode != CursorGrabMode::None || !cursor.visible) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

// -------------------------------------------------------------- Startargumente

#[derive(Clone, Debug, PartialEq, Eq)]
enum StartArgs {
    Solo,
    Host(u16),
    Join { address: String, code: String },
    Load { path: PathBuf, port: Option<u16> },
}

fn parse_start_args(args: &[String]) -> Result<Option<StartArgs>, String> {
    let Some(at) = args
        .iter()
        .position(|a| a.starts_with("--") && a != "--demo")
    else {
        return Ok(None);
    };
    let value = |offset: usize| args.get(at + offset).filter(|a| !a.starts_with("--"));
    match args[at].as_str() {
        "--load-save" => {
            let path = PathBuf::from(value(1).ok_or("--load-save braucht einen Dateipfad.")?);
            let mode = parse_start_args(&args[at + 2..])?;
            let port = match mode {
                Some(StartArgs::Host(port)) => Some(port),
                None | Some(StartArgs::Solo) => None,
                _ => return Err("--load-save nur mit --host oder --solo verwenden.".into()),
            };
            Ok(Some(StartArgs::Load { path, port }))
        }
        "--solo" => Ok(Some(StartArgs::Solo)),
        "--host" => match value(1) {
            None => Ok(Some(StartArgs::Host(DEFAULT_PORT))),
            Some(port) => port
                .parse()
                .map(|port| Some(StartArgs::Host(port)))
                .map_err(|_| format!("--host: \"{port}\" ist kein Port.")),
        },
        "--join" => match (value(1), value(2)) {
            (Some(address), Some(code)) => Ok(Some(StartArgs::Join {
                address: address.clone(),
                code: code.clone(),
            })),
            _ => Err("--join braucht Adresse und Code.".into()),
        },
        other => Err(format!("Unbekanntes Startargument {other}.")),
    }
}

fn apply_start_args(
    mut done: Local<bool>,
    mut inputs: ResMut<Inputs>,
    mut state: ResMut<MenuState>,
    mut requests: ResMut<NetRequests>,
) {
    if std::mem::replace(&mut *done, true) {
        return;
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty()
        && let Ok(text) = std::env::var(START_VARIABLE)
    {
        args = text.split_whitespace().map(str::to_string).collect();
    }
    // Expliziter separater Testpfad; niemals automatisch den persönlichen
    // Speicherplatz schreiben. Nach 60 tatsächlich simulierten Ticks beenden.
    let auto = if let Some(at) = args.iter().position(|a| a == "--save-and-exit") {
        if args.get(at + 1).is_none_or(|a| a.starts_with("--")) {
            state.notice = Some("--save-and-exit braucht einen Dateipfad.".into());
            return;
        }
        let path = PathBuf::from(args.remove(at + 1));
        args.remove(at);
        Some(path)
    } else {
        None
    };
    let parsed = parse_start_args(&args);
    if auto.is_some() {
        if !matches!(
            &parsed,
            Ok(Some(
                StartArgs::Solo | StartArgs::Host(_) | StartArgs::Load { .. }
            ))
        ) {
            state.notice = Some("--save-and-exit braucht eine Solo- oder Hostrunde.".into());
            return;
        }
        state.auto_save = auto.map(|path| (path, 60));
    }
    match parsed {
        Ok(None) => {}
        Ok(Some(StartArgs::Load { path, port })) => {
            state.log_code = port.is_some();
            requests.0.push(NetRequest::Load {
                path: Some(path),
                port,
            });
        }
        Ok(Some(StartArgs::Solo)) => { state.page=HomePage::CreateSolo; state.commands.push(MenuAction::Solo); },
        Ok(Some(StartArgs::Host(port))) => {
            inputs.port = port.to_string();
            state.log_code = true;
            state.page=HomePage::CreateHost;
            state.commands.push(MenuAction::Host);
        }
        Ok(Some(StartArgs::Join { address, code })) => {
            state.page = HomePage::Join;
            inputs.address = address;
            inputs.code = code;
            state.commands.push(MenuAction::Join);
        }
        Err(error) => {
            warn!("{error}");
            state.notice = Some(error);
        }
    }
}

fn auto_save(role: Res<Role>, mut state: ResMut<MenuState>, mut requests: ResMut<NetRequests>) {
    if *role == Role::Guest {
        return;
    }
    let Some((_, ticks)) = &mut state.auto_save else {
        return;
    };
    *ticks = ticks.saturating_sub(1);
    if *ticks == 0 {
        let (path, _) = state.auto_save.take().unwrap();
        requests.0.push(NetRequest::Save {
            path: Some(path),
            exit_after: true,
        });
    }
}

fn log_invite(state: Res<MenuState>, host: Res<HostInfo>, mut logged: Local<Option<String>>) {
    if state.log_code && *logged != host.code {
        logged.clone_from(&host.code);
        if let (Some(_), Some(port)) = (&host.code, host.port) {
            info!("Einladung bereit: Port {port}. Code im Spielmenü anzeigen.");
        }
    }
}

// ------------------------------------------------------------------ Bedienung

fn allowed_action(modal: Modal, action: MenuAction) -> bool {
    match modal {
        Modal::None => !matches!(
            action,
            MenuAction::Change(..)
                | MenuAction::Preview(..)
                | MenuAction::SettingsCategory(..)
                | MenuAction::ApplyWorldTitle
                | MenuAction::SaveNow
                | MenuAction::LeaveNow
                | MenuAction::ApplyOptions
                | MenuAction::Bindings
                | MenuAction::BindCapture(..)
                | MenuAction::BindClear(..)
                | MenuAction::BindReset
                | MenuAction::BindAccept
                | MenuAction::BindCancel
        ),
        Modal::Settings => matches!(
            action,
            MenuAction::Change(..)
                | MenuAction::Preview(..)
                | MenuAction::SettingsCategory(..)
                | MenuAction::Back
                | MenuAction::ApplyOptions
                | MenuAction::Bindings
                | MenuAction::BindCapture(..)
                | MenuAction::BindClear(..)
                | MenuAction::BindReset
                | MenuAction::BindAccept
                | MenuAction::BindCancel
        ),
        Modal::RenameWorld => matches!(action,MenuAction::ApplyWorldTitle|MenuAction::Back),
        Modal::ConfirmSave => matches!(action, MenuAction::SaveNow | MenuAction::Back),
        Modal::ConfirmLeave => matches!(action, MenuAction::LeaveNow | MenuAction::Back),
        Modal::Production | Modal::Research | Modal::Gallery | Modal::SandboxTools => action==MenuAction::Back,
        Modal::Report | Modal::WorldEditor => false, // exclusive local modal owners
    }
}
/// No queued action from a former route can start a round or bypass a
/// form. CLI selects the existing explicit create/join route before queuing.
fn allowed_page_action(modal: Modal, page: HomePage, game: GameState, action: MenuAction) -> bool {
    if !allowed_action(modal, action) { return false; }
    if modal != Modal::None { return true; }
    use MenuAction::*;
    match game {
        GameState::Menu => match page {
            HomePage::Home => matches!(action, OpenSolo|OpenCoop|Options|Report|Quit|Gallery),
            HomePage::Solo => matches!(action, SelectWorld(_)|RenameWorld(_)|LoadSolo|LoadModeSolo(_)|OpenCreate|Back),
            HomePage::Coop => matches!(action, OpenHost|OpenJoin|Back),
            HomePage::Host => matches!(action, SelectWorld(_)|RenameWorld(_)|LoadHost|LoadModeHost(_)|OpenCreate|AdvancedHost|Back),
            HomePage::Join => matches!(action, Join|Back|Retry|JoinRulesPage(..)|AcceptJoinRules(_)),
            HomePage::CreateSolo => matches!(action, Solo|CampaignSolo|FreeplaySolo|SandboxSolo|Back),
            HomePage::CreateHost => matches!(action, Host|CampaignHost|FreeplayHost|SandboxHost|Back),
        },
        GameState::Playing => matches!(action,
            Resume|WorldProfile|Gallery|Production|Research|SandboxTools|Options|Report|Leave|Save|Retry|NewInvite|TunnelStart|TunnelStop|ToggleTunnelHelp|CopyAddress|CopyCode|CopyBoth),
    }
}
/// Stale entities from the previous editor stage cannot dispatch another
/// change or Apply. Back is always the stage-local escape, not gameplay.
fn allowed_binding_action(state: &MenuState, action: MenuAction) -> bool {
    match state.binding_page.as_ref() {
        Some(BindingPage::List) => matches!(
            action,
            MenuAction::BindCapture(..)
                | MenuAction::BindClear(..)
                | MenuAction::BindReset
                | MenuAction::Back
        ),
        Some(BindingPage::Listening(..)) => {
            matches!(action, MenuAction::BindCancel | MenuAction::Back)
        }
        Some(BindingPage::Confirm(offer)) => {
            matches!(action, MenuAction::BindCancel | MenuAction::Back)
                || (action == MenuAction::BindAccept && offer.proposal.is_some())
        }
        None => !matches!(
            action,
            MenuAction::BindCapture(..)
                | MenuAction::BindClear(..)
                | MenuAction::BindReset
                | MenuAction::BindAccept
                | MenuAction::BindCancel
        ),
    }
}
fn on_activate(
    event: On<Activate>,
    buttons: Query<&MenuAction, Without<InteractionDisabled>>,
    game: Res<State<GameState>>,
    mode: Res<InputMode>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    if *game.get()==GameState::Playing&&*mode!=InputMode::Menu{return;}
    if let Ok(action) = buttons.get(event.entity)
        && allowed_page_action(state.modal, state.page, *game.get(), *action)
        && allowed_binding_action(&state, *action)
    {
        if state.commands.contains(action) {return;}
        state.commands.push(*action);
        // Preview itself is the requested cue at the slider's real gain.
        if !matches!(action, MenuAction::Preview(_)) {
            signals.emit(if *action == MenuAction::Back {
                UiSignal::Back
            } else {
                UiSignal::Activate
            });
        }
    }
}

fn submit_with_enter(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    fields: Query<&Field>,
    mut state: ResMut<MenuState>,
 ) {
    if state.modal != Modal::None
        || !(keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter))
    {
        return;
    }
    match focus.get().and_then(|entity| fields.get(entity).ok()) {
        // Editing Seed/Port is not permission to start a new world.
        Some(Field::Port|Field::Seed|Field::WorldTitle) => {},
        Some(Field::Address|Field::Code) if !state.commands.contains(&MenuAction::Join) => state.commands.push(MenuAction::Join),
        Some(_) => {},
        None => {}
    }
}

/// Settings is the only UI owner allowed to open the local preview gate.
/// Runs after actual modal/Escape/reconnect/actions before AudioSet::Mix.
/// Absence (e.g. isolated mixer or menu changed) fails closed.
fn publish_settings_preview(
    state: Res<MenuState>,
    mode: Res<InputMode>,
    audio: Option<ResMut<crate::audio::mixer::AudioRequests>>,
) {
    if let Some(mut audio) = audio {
        audio.settings_preview_active(
            state.modal == Modal::Settings && *mode == InputMode::Menu,
        );
    }
}
fn settings_candidate(state: &MenuState, prefs: &Preferences) -> Preferences {
    let mut candidate = prefs.clone();
    if let Some(draft) = state.controller_draft.as_ref() {
        candidate.controller = draft.clone();
    }
    candidate
}
fn run_commands(
    mut commands: Commands,
    mut state: ResMut<MenuState>,
    mut requests: ResMut<NetRequests>,
    mut tunnel: ResMut<HostTunnel>,
    mut mode: ResMut<InputMode>,
    mut exit: MessageWriter<AppExit>,
    inputs: Res<Inputs>,
    host: Res<HostInfo>,
    mut save_notice: ResMut<SaveNotice>,
    game: Res<State<GameState>>,
    mut prefs: ResMut<Preferences>,
    mut signals: ResMut<UiSignals>,
    mut audio: Option<ResMut<crate::audio::mixer::AudioRequests>>,
    mut report: Option<ResMut<ReportControl>>,
    (mut production,campaign,mut editor,mode_record,ctx,role,gallery,status,join_offer,sandbox):(Option<ResMut<ProductionSelection>>,Option<Res<FrozenCampaignProfile>>,Option<ResMut<FreeplayEditor>>,Option<Res<crate::session::mode::ModeRecord>>,Option<Res<crate::test_world::Context>>,Res<Role>,Option<Res<super::achievement_gallery::AchievementGallery>>,Res<NetStatus>,Option<Res<crate::net::mode_sync::JoinOffer>>,Option<Res<SandboxAvailability>>),
) {
    if state.commands.is_empty() {
        return;
    }
    // One navigation edge per frame, even a simultaneous pointer Activate,
    // keyboard Escape and pad B. An accepted Back has priority and never
    // leaks through to the next page or the underlying game.
    let queued=std::mem::take(&mut state.commands);
    if *game.get()==GameState::Playing&&*mode!=InputMode::Menu{return;}
    let valid=|a:MenuAction|(!(*game.get()==GameState::Menu&&matches!(*status,NetStatus::Connecting))||matches!(a,MenuAction::Back|MenuAction::JoinRulesPage(..)|MenuAction::AcceptJoinRules(_)))&&allowed_page_action(state.modal,state.page,*game.get(),a)&&allowed_binding_action(&state,a);
    let next=queued.iter().copied().find(|a|*a==MenuAction::Back&&valid(*a)).or_else(||queued.iter().copied().find(|a|valid(*a)));
    for action in next.into_iter() {
        if !allowed_page_action(state.modal, state.page, *game.get(), action)
            || !allowed_binding_action(&state, action)
        {
            continue;
        }
        if interrupts_loss_autoresume(action) {
            state.opened_by_loss=false;
        }
        state.notice = None;
        save_notice.0 = None;
        let action = match action {
            MenuAction::Retry => state.last_attempt.unwrap_or(MenuAction::Join),
            action => action,
        };
        match action {
            MenuAction::OpenSolo | MenuAction::OpenCoop | MenuAction::OpenHost | MenuAction::OpenJoin | MenuAction::OpenCreate => {
                if *game.get()==GameState::Menu {
                    state.page=match action {
                        MenuAction::OpenSolo=>HomePage::Solo,
                        MenuAction::OpenCoop=>HomePage::Coop,
                        MenuAction::OpenHost=>HomePage::Host,
                        MenuAction::OpenJoin=>HomePage::Join,
                        _ if state.page.hosting()=>HomePage::CreateHost,
                        _=>HomePage::CreateSolo,
                    };
                    state.invite_on_entry=false;
                    state.last_attempt=None;
                    state.focus_target=match state.page {
                        HomePage::Join=>Some(field_key(Field::Address)),
                        HomePage::Coop=>Some(action_key(MenuAction::OpenHost)),
                        HomePage::Solo|HomePage::Host=>active_choice(&state).map(|c|action_key(MenuAction::SelectWorld(c))).or_else(||Some(action_key(MenuAction::OpenCreate))),
                        HomePage::CreateSolo|HomePage::CreateHost=>Some(field_key(Field::Seed)),
                        _=>None,
                    };
                    if action==MenuAction::OpenCreate {state.pending_title=None;commands.queue(|world:&mut World|{let mut i=world.resource_mut::<Inputs>();i.seed.clear();i.title.clear();});}
                    // The save list is refreshed on each actual Menu entry; no disk reads on every frame.
                }
            }
            MenuAction::SelectWorld(choice)=>{
                if world_available(&state,choice) { state.selected_world=Some(choice);state.focus_target=Some(action_key(action)); }
            }
            MenuAction::RenameWorld(slot)=>{
                if active_choice(&state)!=Some(WorldChoice::Explicit(slot))||matches!(*status,NetStatus::Connecting){continue;}
                let expected=state.world_titles.raw(slot).map(str::to_owned);
                state.rename_target=Some((slot,expected.clone()));
                state.notice=None;state.modal=Modal::RenameWorld;
                state.focus_target=Some(field_key(Field::WorldTitle));
                commands.queue(move|world:&mut World|world.resource_mut::<Inputs>().title=expected.unwrap_or_default());
            }
            MenuAction::ApplyWorldTitle=>{
                let Some((slot,expected))=state.rename_target.clone()else{continue};
                if active_choice(&state)!=Some(WorldChoice::Explicit(slot)){continue}
                let title=inputs.title.clone();
                let local_ctx=ctx.as_deref().unwrap_or_else(||crate::test_world::active());
                match state.world_titles.name(local_ctx,slot,expected.as_deref(),&title){
                    Ok(())=>{
                        state.rename_target=None;state.modal=Modal::None;
                        state.focus_target=Some(action_key(MenuAction::SelectWorld(WorldChoice::Explicit(slot))));
                        state.notice=None;
                    }
                    Err(err)=>{warn!("Local world title rejected: {err}");state.notice=Some(prefs.language.text("Name konnte nicht gespeichert werden. Bisheriger Name bleibt erhalten.","Could not save local name. Previous name retained.").into());signals.emit(UiSignal::Reject);}
                }
            }
            MenuAction::Gallery=>{
                if gallery.is_some(){state.modal=Modal::Gallery;state.focus_target=Some(action_key(MenuAction::Back));}
            }
            MenuAction::AdvancedHost => {
                state.advanced_host = !state.advanced_host;
                state.focus_target = Some(if state.advanced_host {
                    field_key(Field::Port)
                } else {
                    action_key(MenuAction::AdvancedHost)
                });
            }
            MenuAction::ToggleTunnelHelp => {
                state.tunnel_help = !state.tunnel_help;
                state.focus_target = Some(action_key(MenuAction::ToggleTunnelHelp));
            }
            MenuAction::Solo => {
                let seed=match inputs.seed(){Ok(seed)=>seed.or_else(crate::review_ui::wear_seed).unwrap_or_else(new_world_seed),Err(e)=>{state.notice=Some(e);continue;}};
                commands.queue(move |world: &mut World| {
                if let Err(e)=crate::session::begin_new_solo(world,seed){error!("Runde kann nicht gestartet werden: {e}"); if let Some(mut toasts)=world.get_resource_mut::<crate::input::Toasts>(){toasts.0.push(e);}}
                });
            },
            MenuAction::CampaignSolo|MenuAction::CampaignHost=>{
                if editor.is_none(){continue}
                let port=if action==MenuAction::CampaignHost{match inputs.port(){Ok(p)=>Some(p),Err(err)=>{state.notice=Some(err);continue;}}}else{None};
                let seed=match inputs.seed(){Ok(seed)=>seed.or_else(crate::review_ui::wear_seed).unwrap_or_else(new_world_seed),Err(e)=>{state.notice=Some(e);continue;}};
                state.invite_on_entry=port.is_some();
                let title=inputs.title.clone();
                commands.queue(move|world:&mut World|{
                    if *world.resource::<State<GameState>>().get()!=GameState::Menu||!matches!(world.resource::<NextState<GameState>>(),NextState::Unchanged){return}
                    let result=(||->Result<(),String>{
                        let ctx=crate::test_world::for_world(world).clone();
                        let requested=crate::session::mode::WorldMode::Campaign;
                        let plan=crate::session::LocalRoundPlan::prepare_standard_mode(seed,requested,&ctx)?;
                        let pending=PendingTitle::prepare(&ctx,plan.mode_id().ok_or("Missing new world identity")?,requested,&title)?;
                        if let Some(port)=port{crate::net::sync::queue_mode_host(world,port,plan)?}else{plan.install(world,Role::Solo)?}
                        world.resource_mut::<MenuState>().pending_title=pending;Ok(())
                    })();
                    if let Err(err)=result{world.resource_mut::<MenuState>().notice=Some(err);}
                });
                break;
            }
            MenuAction::FreeplaySolo|MenuAction::FreeplayHost|MenuAction::SandboxSolo|MenuAction::SandboxHost=>{
                let Some(editor)=editor.as_deref_mut()else{continue};
                let local_ctx=ctx.as_deref().unwrap_or_else(||crate::test_world::active());
                let sandbox=matches!(action,MenuAction::SandboxSolo|MenuAction::SandboxHost);
                if sandbox&&!local_ctx.is_isolated(){state.notice=Some(prefs.language.text("Sandbox nur in markiertem Testprofil.","Sandbox requires a marked test profile.").into());continue}
                if world_titles::normalize(&inputs.title).is_err(){continue}
                let host=matches!(action,MenuAction::FreeplayHost|MenuAction::SandboxHost);
                let port=if host{match inputs.port(){Ok(p)=>Some(p),Err(err)=>{state.notice=Some(err);continue;}}}else{None};
                let intent=match (sandbox,host){(true,true)=>EditorIntent::HostSandbox,(true,false)=>EditorIntent::SoloSandbox,(false,true)=>EditorIntent::HostFreeplay,(false,false)=>EditorIntent::SoloFreeplay};
                let seed=match inputs.seed(){Ok(seed)=>seed.unwrap_or_else(new_world_seed),Err(e)=>{state.notice=Some(e);continue;}};
                match editor.open(crate::balancing::strata::WorldSeed(seed),intent){
                    Ok(())=>{state.modal=Modal::WorldEditor;state.focus_target=None;state.editor_host_port=port;state.editor_return_focus=Some(action);},
                    Err(err)=>{state.notice=Some(err);signals.emit(UiSignal::Reject);}
                }
            }
            MenuAction::WorldProfile=>{
                if editor.is_none()||mode_record.is_none(){continue}
                commands.queue(|world:&mut World|{
                    let result=(||->Result<(),String>{
                        let values=world.resource::<Balancing>().clone();
                        let volume=world.resource::<crate::planet::ice::IceWorld>().volume().ok_or("no volume profile")?.profile.clone();
                        let campaign=world.get_resource::<FrozenCampaignProfile>().cloned();
                        let expedition=world.get_resource::<crate::balancing::campaign::ExpeditionSettings>().cloned();
                        world.resource_mut::<FreeplayEditor>().open_existing_with_expedition(&values,&volume,campaign.as_ref(),expedition.as_ref(),EditorIntent::SoloFreeplay)
                    })();
                    let mut state=world.resource_mut::<MenuState>();
                    match result{Ok(())=>{state.modal=Modal::WorldEditor;state.focus_target=None;state.editor_host_port=None;state.editor_return_focus=Some(MenuAction::WorldProfile);},Err(err)=>state.notice=Some(err)}
                });
            }
            MenuAction::LoadModeSolo(slot)|MenuAction::LoadModeHost(slot)=>{
                if active_choice(&state)!=Some(WorldChoice::Explicit(slot))||matches!(*status,NetStatus::Connecting){continue;}
                let local_ctx=ctx.as_deref().unwrap_or_else(||crate::test_world::active());
                let port=if matches!(action,MenuAction::LoadModeHost(_)){match inputs.port(){Ok(p)=>Some(p),Err(err)=>{state.notice=Some(err);continue;}}}else{None};
                match slot.path(local_ctx){
                    Ok(path)=>{state.invite_on_entry=port.is_some();requests.0.push(NetRequest::Load{path:Some(path),port});},
                    Err(err)=>state.notice=Some(err)
                }
            }
            MenuAction::Save => {
                if *role==Role::Guest{continue;}
                let local_ctx=ctx.as_deref().unwrap_or_else(||crate::test_world::active());
                if crate::save::path_for_active_mode(local_ctx,mode_record.as_deref(),campaign.is_some()).is_ok_and(|p| p.exists()) {
                    state.modal = Modal::ConfirmSave;
                    state.focus_target = Some(action_key(MenuAction::Back));
                } else {
                    requests.0.push(NetRequest::Save {
                        path: None,
                        exit_after: false,
                    });
                }
            }
            MenuAction::SaveNow => {
                if *role==Role::Guest{continue;}
                state.modal = Modal::None;
                state.focus_target = Some(action_key(MenuAction::Save));
                requests.0.push(NetRequest::Save {
                    path: None,
                    exit_after: false,
                });
            }
            MenuAction::Report => {
                if playtest_report::build_id().is_none() {
                    state.notice=Some(prefs.language.text("Keine verifizierbare Build-ID. Bericht nicht verfügbar.","No usable build ID. Report unavailable.").into());
                    signals.emit(UiSignal::Reject);
                } else if let Some(report)=report.as_deref_mut() {
                    if !report.open && !report.requested {
                        report.requested=true;
                        report.outcome=None;
                        state.modal=Modal::Report;
                        state.focus_target=None;
                    }
                } else {
                    state.notice=Some(prefs.language.text("Lokaler Bericht noch nicht verfügbar.","Local report not available yet.").into());
                }
            }
            MenuAction::Production => {
                if *game.get()==GameState::Playing && *mode==InputMode::Menu {
                    state.modal=Modal::Production;
                    if let Some(p)=production.as_deref_mut(){p.0=Scope::Team;}
                    state.focus_target=Some(action_key(MenuAction::Back));
                }
            }
            MenuAction::SandboxTools => {
                if *game.get()==GameState::Playing && *mode==InputMode::Menu && sandbox.as_deref().is_some_and(|s|s.0) {
                    state.modal=Modal::SandboxTools;
                    state.focus_target=Some(action_key(MenuAction::Back));
                }
            }
            MenuAction::Research => {
                if *game.get()==GameState::Playing && *mode==InputMode::Menu && campaign.is_some() {
                    state.modal=Modal::Research;
                    state.focus_target=Some(action_key(MenuAction::Back));
                }
            }
            MenuAction::Options => {
                // A new modal never inherits a previous pending/playing
                // audition, even if close/reopen commands share one frame.
                if let Some(audio) = audio.as_deref_mut() {
                    audio.cancel_preview();
                }
                state.options_before = Some(prefs.clone());
                state.controller_draft = Some(prefs.controller.clone());
                state.binding_page = None;
                state.binding_message = None;
                state.settings_category=options::Category::Graphics;
                state.settings_jump=None;
                state.notice=None;
                state.modal = Modal::Settings;
                state.focus_target = Some(action_key(MenuAction::Back));
            }
            MenuAction::SettingsCategory(category)=>{
                // Native category activation moves the one existing ScrollArea,
                // never changes preferences or opens another settings modal.
                state.settings_category=category;
                state.settings_jump=Some((category,true));
            }
            MenuAction::Change(setting, d) => {
                setting.adjust(&mut prefs, d);
                // Ordinary local options retain the established live preview;
                // mapping proposals are not active until successful Apply.
                if let Some(draft) = state.controller_draft.as_mut() {
                    draft.deadzone = prefs.controller.deadzone;
                    draft.look_sensitivity = prefs.controller.look_sensitivity;
                }
            }
            MenuAction::Bindings => {
                state
                    .controller_draft
                    .get_or_insert_with(|| prefs.controller.clone());
                state.binding_page = Some(BindingPage::List);
                state.binding_message = None;
                state.focus_target = Some(action_key(MenuAction::Back));
            }
            MenuAction::BindCapture(action, alt) => {
                state.binding_page = Some(BindingPage::Listening(action, alt));
                state.binding_message = None;
                state.focus_target = Some(action_key(MenuAction::BindCancel));
            }
            MenuAction::BindClear(action, alt) => {
                let result = state
                    .controller_draft
                    .as_mut()
                    .expect("settings controller draft")
                    .clear_native_slot(action, alt);
                state.binding_message = Some(match result {
                    Ok(()) => prefs
                        .language
                        .text(
                            "Belegung im Entwurf entfernt.",
                            "Binding removed from draft.",
                        )
                        .into(),
                    Err(_) => {
                        signals.emit(UiSignal::Reject);
                        prefs
                            .language
                            .text(
                                "Mindestens eine Taste pro Aktion behalten.",
                                "Keep at least one button per action.",
                            )
                            .into()
                    }
                });
                state.focus_target = Some(action_key(MenuAction::BindCapture(action, alt)));
            }
            MenuAction::BindReset => {
                let result = state
                    .controller_draft
                    .as_mut()
                    .expect("settings controller draft")
                    .reset_native_buttons();
                state.binding_message = Some(match result {
                    Ok(()) => prefs
                        .language
                        .text(
                            "Standardbelegung im Entwurf wiederhergestellt.",
                            "Default bindings restored in draft.",
                        )
                        .into(),
                    Err(_) => {
                        signals.emit(UiSignal::Reject);
                        prefs
                            .language
                            .text(
                                "Standardbelegung konnte nicht wiederhergestellt werden.",
                                "Could not restore default bindings.",
                            )
                            .into()
                    }
                });
                state.focus_target = Some(action_key(MenuAction::BindReset));
            }
            MenuAction::BindAccept => {
                if let Some(BindingPage::Confirm(offer)) = state.binding_page.take() {
                    let result = offer
                        .proposal
                        .as_ref()
                        .ok_or("no valid proposal".to_owned())
                        .and_then(|p| {
                            state
                                .controller_draft
                                .as_mut()
                                .expect("settings controller draft")
                                .apply_controller_proposal(p)
                        });
                    state.binding_message = Some(match result {
                        Ok(()) => prefs
                            .language
                            .text(
                                "Belegung im Entwurf übernommen. In Einstellungen speichern.",
                                "Binding added to draft. Save in Settings.",
                            )
                            .into(),
                        Err(_) => {
                            signals.emit(UiSignal::Reject);
                            prefs
                                .language
                                .text(
                                    "Konflikt oder veralteter Entwurf – keine Änderung.",
                                    "Conflict or stale draft – no change made.",
                                )
                                .into()
                        }
                    });
                    state.binding_page = Some(BindingPage::List);
                    state.focus_target = Some(action_key(MenuAction::BindCapture(
                        offer.action,
                        offer.alternative,
                    )));
                }
            }
            MenuAction::BindCancel => {
                cancel_binding_stage(&mut state);
            }
            MenuAction::Preview(setting) => {
                if let (Some(target), Some(audio)) =
                    (setting.preview_target(), audio.as_deref_mut())
                {
                    audio.preview(target);
                }
            }
            MenuAction::ApplyOptions => {
                let candidate = settings_candidate(&state, &prefs);
                match candidate.save() {
                    Ok(()) => {
                        *prefs = candidate;
                        state.modal = Modal::None;
                        state.options_before = None;
                        state.controller_draft = None;
                        state.binding_page = None;
                        state.binding_message = None;
                        state.focus_target = Some(action_key(MenuAction::Options));
                        state.notice = Some("Einstellungen gespeichert.".into());
                    }
                    Err(error) => {
                        state.notice = Some(format!("Einstellungen: {error}"));
                        signals.emit(UiSignal::Reject);
                    }
                }
            }
            MenuAction::Back => {
                if state.binding_page.is_some() {
                    cancel_binding_stage(&mut state);
                    continue;
                }
                let old = state.modal;
                if old == Modal::None
                    && *game.get() == GameState::Menu
                    && state.page != HomePage::Home
                {
                    let page=state.page;
                    state.page=page.back().unwrap_or_default();
                    state.invite_on_entry=false;
                    state.focus_target=Some(action_key(match page {
                        HomePage::Solo=>MenuAction::OpenSolo,
                        HomePage::Coop=>MenuAction::OpenCoop,
                        HomePage::Host=>MenuAction::OpenHost,
                        HomePage::Join=>MenuAction::OpenJoin,
                        HomePage::CreateSolo|HomePage::CreateHost=>MenuAction::OpenCreate,
                        HomePage::Home=>MenuAction::OpenSolo,
                    }));
                    // Only connection-owning pages cancel an actual pending
                    // connection; browsing local worlds never issues Leave.
                    if page==HomePage::Join || (page.hosting()&&matches!(*status,NetStatus::Connecting)) {
                        requests.0.push(NetRequest::Leave);
                    }
                    state.last_attempt=None;
                    continue;
                }
                if old == Modal::Settings
                    && let Some(previous) = state.options_before.take()
                {
                    *prefs = previous;
                }
                if old==Modal::RenameWorld{
                    state.rename_target=None;state.modal=Modal::None;state.notice=None;
                    state.focus_target=active_choice(&state).map(|c|action_key(MenuAction::SelectWorld(c)));
                    continue;
                }
                if old == Modal::Settings {
                    state.settings_jump=None;
                    state.controller_draft = None;
                    state.binding_message = None;
                }
                state.modal = Modal::None;
                state.focus_target = Some(action_key(match old {
                    Modal::Settings => MenuAction::Options,
                    Modal::Production => MenuAction::Production,
                    Modal::Research => MenuAction::Research,
                    Modal::SandboxTools => MenuAction::SandboxTools,
                    Modal::Gallery => MenuAction::Gallery,
                    Modal::ConfirmSave => MenuAction::Save,
                    Modal::ConfirmLeave => MenuAction::Leave,
                    _ => MenuAction::Resume,
                }));
            }
            MenuAction::LoadSolo => {if active_choice(&state)==Some(WorldChoice::Legacy){requests.0.push(NetRequest::Load{path:None,port:None});}},
            MenuAction::LoadHost => {if active_choice(&state)!=Some(WorldChoice::Legacy)||matches!(*status,NetStatus::Connecting){continue;} match inputs.port() {
                Ok(port) => {
                    state.invite_on_entry = state.page == HomePage::Host;
                    requests.0.push(NetRequest::Load {
                        path: None,
                        port: Some(port),
                    });
                }
                Err(error) => state.notice = Some(error),
            }},
            MenuAction::JoinRulesPage(token,delta)=>{
                if *game.get()==GameState::Menu&&matches!(*status,NetStatus::Connecting)&&join_offer.as_deref().is_some_and(|o|o.token==token){
                    let offer=join_offer.as_deref().unwrap();let max_page=offer.review.differences.len().saturating_sub(1)/JOIN_DIFF_PAGE;
                    state.join_review_page=state.join_review_page.saturating_add_signed(delta as isize).min(max_page);
                }
            }
            MenuAction::AcceptJoinRules(token)=>{
                if *game.get()==GameState::Menu&&matches!(*status,NetStatus::Connecting)&&join_offer.as_deref().is_some_and(|o|o.token==token){
                    commands.insert_resource(crate::net::mode_sync::JoinAccepted(token));
                }
            }
            MenuAction::Host | MenuAction::Join => {
                if *game.get()==GameState::Menu&&matches!(*status,NetStatus::Connecting){continue;}
                state.last_attempt = Some(action);
                let request = if action == MenuAction::Host {
                    inputs.host()
                } else {
                    inputs.join()
                };
                match request {
                    Ok(request) => {
                        if action == MenuAction::Host {
                            state.invite_on_entry = state.page.hosting();
                        }
                        requests.0.push(request);
                    }
                    Err(error) => {
                        state.notice = Some(error);
                        signals.emit(UiSignal::Reject);
                    }
                }
            }
            MenuAction::Leave => {
                if *game.get() == GameState::Playing {
                    state.modal = Modal::ConfirmLeave;
                    state.focus_target = Some(action_key(MenuAction::Back));
                } else {
                    tunnel.0.stop();
                    requests.0.push(NetRequest::Leave);
                }
            }
            MenuAction::LeaveNow => {
                state.modal = Modal::None;
                tunnel.0.stop();
                requests.0.push(NetRequest::Leave);
            }
            MenuAction::Quit => {
                exit.write(AppExit::Success);
            }
            MenuAction::Resume => *mode = InputMode::Play,
            MenuAction::NewInvite => requests.0.push(NetRequest::NewInvite),
            MenuAction::TunnelStart => {
                if let Some(port) = host.port {
                    tunnel.0.start(port);
                }
            }
            MenuAction::TunnelStop => tunnel.0.stop(),
            MenuAction::CopyAddress | MenuAction::CopyCode | MenuAction::CopyBoth => {
                let address = public_address(&tunnel.0, &host);
                let text = match action {
                    MenuAction::CopyAddress => address,
                    MenuAction::CopyCode => host.code.clone(),
                    _ => address
                        .zip(host.code.clone())
                        .map(|(a, c)| format!("{a} {c}")),
                };
                if let Some(text) = text {
                    state.copy_pending = Some(copy(&mut commands, text));
                }
            }
            MenuAction::Retry => {}
        }
    }
}

fn new_world_seed()->u64{
    let mut seed=[0u8;8];
    if getrandom::fill(&mut seed).is_ok(){return u64::from_le_bytes(seed)}
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0,|t|t.as_nanos() as u64)
}
fn sync_mode_editor(world:&mut World){
    if world.resource::<MenuState>().modal!=Modal::WorldEditor{return}
    let Some(mut editor)=world.get_resource_mut::<FreeplayEditor>()else{return};
    let Some(outcome)=editor.take_outcome()else{return};
    let playing=*world.resource::<State<GameState>>().get()==GameState::Playing;
    let port={
        let mut state=world.resource_mut::<MenuState>();
        state.commands.clear();
        state.modal=Modal::None;
        let fallback=if playing{MenuAction::WorldProfile}else if state.page.hosting(){MenuAction::FreeplayHost}else{MenuAction::FreeplaySolo};
        let origin=state.editor_return_focus.take().unwrap_or(fallback);
        state.focus_target=Some(action_key(origin));
        state.editor_host_port.take()
    };
    let EditorOutcome::Create{intent,profile}=outcome else{return};
    if playing||!matches!(world.resource::<NextState<GameState>>(),NextState::Unchanged){
        world.resource_mut::<MenuState>().notice=Some("world creation is only available from main menu".into());return
    }
    let requested=match intent{EditorIntent::SoloSandbox|EditorIntent::HostSandbox=>crate::session::mode::WorldMode::Sandbox,_=>crate::session::mode::WorldMode::Freeplay};
    let title=world.resource::<Inputs>().title.clone();
    let result=(||->Result<(),String>{
        let ctx=crate::test_world::for_world(world).clone();
        let plan=crate::session::LocalRoundPlan::prepare_mode(profile,requested,&ctx)?;
        let pending=PendingTitle::prepare(&ctx,plan.mode_id().ok_or("Missing new world identity")?,requested,&title)?;
        match intent{
            EditorIntent::SoloFreeplay|EditorIntent::SoloSandbox=>plan.install(world,Role::Solo)?,
            EditorIntent::HostFreeplay|EditorIntent::HostSandbox=>{
                let port=port.ok_or("validated host port missing")?;
                world.resource_mut::<MenuState>().invite_on_entry=true;
                crate::net::sync::queue_mode_host(world,port,plan)?;
            }
        }
        world.resource_mut::<MenuState>().pending_title=pending;Ok(())
    })();
    if let Err(err)=result{world.resource_mut::<MenuState>().notice=Some(err);}
}

/// Only a confirmed actual new local ModeRecord can attach a title. No
/// disk attempt occurs before that identity and the real saved slot exist.
fn poll_pending_title(world:&mut World){finish_pending_title(world,false)}
fn finish_pending_title(world:&mut World,menu_boundary:bool){
    let Some(mut pending)=world.resource_mut::<MenuState>().pending_title.take()else{return};
    let playing=*world.resource::<State<GameState>>().get()==GameState::Playing;
    if !menu_boundary&&playing{
        let role=*world.resource::<Role>();
        let campaign=world.contains_resource::<FrozenCampaignProfile>();
        if !world.get_resource::<crate::session::mode::ModeRecord>().is_some_and(|r|pending.associate(r,role,campaign)){return}
    }else if !menu_boundary{
        // A queued HostMode may still be binding its actual local port.
        world.resource_mut::<MenuState>().pending_title=Some(pending);return
    }
    if !pending.associated(){return}
    if !pending.probe_due(menu_boundary){world.resource_mut::<MenuState>().pending_title=Some(pending);return}
    let ctx=crate::test_world::for_world(world).clone();
    let mut state=world.resource_mut::<MenuState>();
    match pending.publish(&ctx,&mut state.world_titles){
        Ok(true)=>{},
        Ok(false) if !menu_boundary=>state.pending_title=Some(pending),
        Ok(false)=>{},
        Err(err)=>warn!("Local creation title not published: {err}"),
    }
}

/// Tunneladresse, ohne Tunnel die Adresse für denselben Rechner.
fn public_address(tunnel: &Tunnel, host: &HostInfo) -> Option<String> {
    tunnel
        .address()
        .or_else(|| host.port.map(|port| format!("127.0.0.1:{port}")))
}

fn read_fields(fields: Query<(&Field, &EditableText)>, mut inputs: ResMut<Inputs>) {
    for (field, text) in &fields {
        let value = text.value().to_string();
        if inputs.get(*field) != value {
            *inputs.get_mut(*field) = value;
        }
    }
}

// -------------------------------------------------------------- Zwischenablage
//
// Bevys `Clipboard` ist ohne das Feature `system_clipboard` nur ein interner
// Puffer. Unter Windows laufen Kopieren und Einfügen deshalb über Hilfsprozesse.

/// Controller supplies edges to the same current menu producer. The
/// E121 native navigation plugin remains the *only* Activate producer.
fn cancel_binding_stage(state: &mut MenuState) {
    let target = match state.binding_page.take() {
        Some(BindingPage::Listening(action, alt)) => {
            state.binding_page = Some(BindingPage::List);
            MenuAction::BindCapture(action, alt)
        }
        Some(BindingPage::Confirm(offer)) => {
            state.binding_page = Some(BindingPage::List);
            MenuAction::BindCapture(offer.action, offer.alternative)
        }
        _ => {
            state.settings_jump=Some((state.settings_category,false));
            MenuAction::Bindings
        },
    };
    state.binding_message = None;
    state.focus_target = Some(action_key(target));
}

/// The actual adapter publishes at most one fresh physical button. While
/// listening, the native gameplay/menu edge fields are empty by construction.
fn receive_binding_capture(
    mut state: ResMut<MenuState>,
    mode: Res<InputMode>,
    prefs: Res<Preferences>,
    frame: Option<Res<ControllerFrame>>,
    capture: Option<Res<ControllerCapture>>,
    mut signals: ResMut<UiSignals>,
) {
    if state.modal != Modal::Settings
        || *mode != InputMode::Menu
        || !capture.as_ref().is_some_and(|c| c.0)
        || state
            .commands
            .iter()
            .any(|a| matches!(a, MenuAction::Back | MenuAction::BindCancel))
    {
        return;
    }
    let Some(BindingPage::Listening(action, alt)) = state.binding_page.as_ref().cloned() else {
        return;
    };
    let Some(button) = frame
        .as_ref()
        .filter(|f| f.armed && f.context == ControllerContext::Menu)
        .and_then(|f| f.candidate)
    else {
        return;
    };
    let Some(draft) = state.controller_draft.as_ref() else {
        return;
    };
    match draft.offer_native_button(action, alt, button) {
        Ok(offer) => {
            state.focus_target = Some(action_key(if offer.proposal.is_some() {
                MenuAction::BindAccept
            } else {
                MenuAction::BindCancel
            }));
            state.binding_page = Some(BindingPage::Confirm(offer));
            state.binding_message = None;
        }
        Err(_) => {
            signals.emit(UiSignal::Reject);
            state.binding_message = Some(
                prefs
                    .language
                    .text(
                        "Taste konnte nicht zugeordnet werden. Nochmals drücken.",
                        "Could not assign button. Try again.",
                    )
                    .into(),
            );
        }
    }
}
fn publish_binding_capture(
    state: Res<MenuState>,
    mode: Res<InputMode>,
    mut capture: Option<ResMut<ControllerCapture>>,
    mut settings: Option<ResMut<ControllerSettingsOpen>>,
) {
    let open = state.modal == Modal::Settings && *mode == InputMode::Menu;
    if let Some(settings) = settings.as_deref_mut() {
        settings.0 = open;
    }
    if let Some(capture) = capture.as_deref_mut() {
        capture.0 = open && matches!(state.binding_page, Some(BindingPage::Listening(..)));
    }
}

fn controller_menu(
    frame: Option<Res<ControllerFrame>>,
    mode: Res<InputMode>,
    focus: Res<InputFocus>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
    focused_actions: Query<&MenuAction, Without<InteractionDisabled>>,
    mut fields: Query<(&Field, &mut EditableText)>,
    mut scrolls: Query<(&ComputedNode, &mut ScrollPosition), With<MenuScroll>>,
) {
    let Some(f) = frame
        .as_deref()
        .filter(|f| f.armed && f.context == ControllerContext::Menu)
    else {
        return;
    };
    if *mode != InputMode::Menu
        || matches!(state.modal,Modal::Report|Modal::WorldEditor)
        || matches!(
            state.binding_page,
            Some(BindingPage::Listening(..) | BindingPage::Confirm(_))
        )
    {
        return;
    }
    if [
        ControlAction::Back,
        ControlAction::Pause,
        ControlAction::UiActivate,
        ControlAction::UiPrevious,
        ControlAction::UiNext,
    ]
    .into_iter()
    .any(|a| f.pressed(a))
    {
        return;
    }
    let down = f.pressed(ControlAction::UiValueDown);
    let up = f.pressed(ControlAction::UiValueUp);
    if state.modal == Modal::Settings && down != up {
        if let Some(MenuAction::Change(setting, _)) = focus
            .get()
            .and_then(|e| focused_actions.get(e).ok())
            .copied()
        {
            if !setting.reset_action() && !state
                .commands
                .iter()
                .any(|a| matches!(a,MenuAction::Change(s,_) if *s==setting))
            {
                state
                    .commands
                    .push(MenuAction::Change(setting, if up { 1 } else { -1 }));
                signals.emit(UiSignal::Activate);
            }
        }
        return;
    }
    if state.modal==Modal::None && f.pressed(ControlAction::UiPaste){
        if let Some(e)=focus.get()&&let Ok((_field,mut text))=fields.get_mut(e)
            &&!text.pending_edits.contains(&TextEdit::Paste){
            text.queue_edit(TextEdit::Paste);
        }
        return;
    }
    let previous=f.pressed(ControlAction::PageUp);
    let next=f.pressed(ControlAction::PageDown);
    if previous!=next && let Ok((node,mut scroll))=scrolls.single_mut(){
        let scale=node.inverse_scale_factor();
        let height=node.size().y*scale;
        let max=(node.content_size().y*scale-height).max(0.);
        if height.is_finite()&&height>0.&&max.is_finite(){
            scroll.0.y=(scroll.0.y+(if next{1.}else{-1.})*height*0.85).clamp(0.,max);
        }
    }
}

/// Fängt das Einfügen der Textfelder ab und reicht den Systemtext nach.
fn paste(
    mut fields: Query<(&Field, &mut EditableText)>,
    mut state: ResMut<MenuState>,
    mut inputs: ResMut<Inputs>,
) {
    if cfg!(windows) {
        for (field, mut text) in &mut fields {
            if text.pending_edits.contains(&TextEdit::Paste) {
                text.pending_edits.retain(|edit| *edit != TextEdit::Paste);
                state.paste = Some((*field, read_clipboard()));
            }
        }
    }
    let Some((target, slot)) = &state.paste else {
        return;
    };
    let Some(result) = slot.lock().unwrap().take() else {
        return;
    };
    let target = *target;
    state.paste = None;
    match result {
        Ok(pasted) => {
            let (own, code) = split_paste(target, &pasted);
            if target == Field::Address
                && let Some(code) = &code
            {
                inputs.address = own.clone();
                inputs.code = code.clone();
            }
            for (field, mut text) in &mut fields {
                if *field == target {
                    if code.is_some() {
                        text.queue_edit(TextEdit::SelectAll);
                    }
                    text.queue_edit(TextEdit::Insert(own.as_str().into()));
                } else if *field == Field::Code
                    && let Some(code) = &code
                {
                    text.queue_edit(TextEdit::SelectAll);
                    text.queue_edit(TextEdit::Insert(code.as_str().into()));
                }
            }
        }
        Err(error) => state.notice = Some(error),
    }
}

/// Text für das Zielfeld und, falls eine Adresse samt Code kam, den Code.
fn split_paste(target: Field, pasted: &str) -> (String, Option<String>) {
    if target==Field::WorldTitle{return (pasted.trim().to_owned(),None)}
    let words: Vec<&str> = pasted.split_whitespace().collect();
    if target != Field::Address || words.len() < 2 {
        return (words.concat(), None);
    }
    let address = words
        .iter()
        .find(|word| word.contains("://"))
        .unwrap_or(&words[0]);
    let code = words
        .last()
        .filter(|word| *word != address && word.chars().all(|c| c.is_ascii_alphanumeric()));
    (address.to_string(), code.map(|code| code.to_string()))
}

fn read_clipboard() -> Pasted {
    let slot = Pasted::default();
    let result = slot.clone();
    thread::spawn(move || {
        let mut command = Command::new("powershell");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        hide_window(&mut command);
        let text = match command.output() {
            Ok(output) if output.status.success() => Ok(String::from_utf8_lossy(&output.stdout)
                .trim_start_matches('\u{feff}')
                .to_string()),
            _ => Err("Die Zwischenablage ließ sich nicht lesen.".to_string()),
        };
        *result.lock().unwrap() = Some(text);
    });
    slot
}

fn copy(commands: &mut Commands, text: String) -> Pasted {
    let slot = Pasted::default();
    let result = slot.clone();
    if cfg!(windows) {
        thread::spawn(move || {
            let mut command = Command::new("clip");
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            hide_window(&mut command);
            let written = command.spawn().and_then(|mut child| {
                if let Some(mut stdin) = child.stdin.take() {
                    stdin.write_all(text.as_bytes())?;
                }
                child.wait()
            });
            *result.lock().unwrap() = Some(match written {
                Ok(status) if status.success() => Ok("Kopiert.".into()),
                _ => Err("Einladung konnte nicht in die Zwischenablage kopiert werden.".into()),
            });
        });
    } else {
        commands.queue(move |world: &mut World| {
            let copied = world
                .get_resource_mut::<Clipboard>()
                .is_some_and(|mut clipboard| clipboard.set_text(text).is_ok());
            *result.lock().unwrap() = Some(if copied {
                Ok("Kopiert.".into())
            } else {
                Err("Zwischenablage konnte nicht geschrieben werden.".into())
            });
        });
    }
    slot
}
fn finish_copy(mut state: ResMut<MenuState>, mut signals: ResMut<UiSignals>) {
    let Some(slot) = &state.copy_pending else {
        return;
    };
    let Some(result) = slot.lock().unwrap().take() else {
        return;
    };
    state.copy_pending = None;
    state.notice = Some(match result {
        Ok(text) => text,
        Err(error) => {
            signals.emit(UiSignal::Reject);
            error
        }
    });
}

// ---------------------------------------------------------------- Darstellung

/// Alles, wovon der Aufbau abhängt.
#[derive(Clone, Debug, PartialEq)]
struct View {
    main: bool,
    role: Role,
    status: NetStatus,
    port: Option<u16>,
    code: Option<String>,
    tunnel: TunnelStatus,
    notice: Option<String>,
    can_retry: bool,
    page: HomePage,
    advanced_host: bool,
    tunnel_help: bool,
    modal: Modal,
    prefs: Preferences,
    binding_page: Option<BindingPage>,
    binding_draft: Option<GamepadConfig>,
    binding_message: Option<String>,
    binding_style: Option<PadStyle>,
    save_preview: Option<String>,
    save_problem: Option<String>,
    campaign_research:bool,
    mode_available:bool,
    sandbox_available:bool,
    active_mode:Option<crate::session::mode::WorldMode>,
    mode_eligible:bool,
    mode_slots:Vec<WorldEntry>,
    selected_world:Option<WorldChoice>,
    world_titles:Titles,
    legacy_modified:Option<SystemTime>,
    slot_problem:Option<String>,
    world_metadata:Option<WorldListMetadata>,
    gallery_available:bool,
    research_shape:Option<ResearchPage>,
    join_offer:Option<crate::net::mode_sync::JoinOffer>,join_review_page:usize,
    live_balance_available:bool,
    sandbox_tools_available:bool,
}

#[derive(Component)]
struct MenuRoot;

/// The scroll owner is always the content, even when the decorative book is
/// the Lunex ShellPanel. This preserves logical scroll on a status rebuild.
#[derive(Component)]
struct MenuScroll;
#[derive(Component)]
struct WorldListFooter;
#[derive(Component,Clone,Copy)]
struct SettingsJumpTab(options::Category);
#[derive(Component,Clone,Copy)]
struct SettingsSection(options::Category);
#[derive(Component,Clone,Copy)]
struct SettingsSelectedDot(options::Category);

fn settings_vertical_extent(node:&ComputedNode,transform:&UiGlobalTransform)->Option<(f32,f32)>{
    if node.is_empty(){return None}
    let half=node.size().y*0.5;
    let a=transform.affine().transform_point2(Vec2::new(0.,-half)).y;
    let b=transform.affine().transform_point2(Vec2::new(0.,half)).y;
    (a.is_finite()&&b.is_finite()&&a<b).then_some((a,b))
}
fn settings_jump_y(current:f32,viewport_top:f32,target_top:f32,scale:f32,max:f32)->Option<f32>{
    if [current,viewport_top,target_top,scale,max].into_iter().any(|v|!v.is_finite())||scale<=0.||max<0.{return None}
    Some((current+(target_top-viewport_top)*scale).clamp(0.,max))
}
/// Scroll directly to the real section's post-layout position, then give
/// native focus to its first actual control on the next Update. Thus Tab
/// and controller navigation enter the chosen group instead of the next
/// category tab, with no synthetic key or competing UI state.
fn navigate_settings_sections(
    mut state:ResMut<MenuState>,
    focus:Res<InputFocus>,
    mut viewport:Query<(&ComputedNode,&UiGlobalTransform,&mut ScrollPosition),With<MenuScroll>>,
    sections:Query<(&SettingsSection,&ComputedNode,&UiGlobalTransform)>,
    controls:Query<(&MenuAction,&ComputedNode,&UiGlobalTransform)>,
){
    if state.modal!=Modal::Settings||state.binding_page.is_some(){if state.settings_jump.is_some(){state.settings_jump=None;}return;}
    let Ok((node,transform,mut offset))=viewport.single_mut()else{return};
    let Some((top,bottom))=settings_vertical_extent(node,transform)else{return};
    // Respect logical UI scale, exact measured geometry and the native
    // ScrollArea clamp instead of guessed row heights (e.g. cockpit text).
    let scale=node.inverse_scale_factor();
    let max=((node.content_size().y-node.size().y)*scale).max(0.);
    let regions=sections.iter().filter_map(|(section,n,t)|settings_vertical_extent(n,t).map(|(a,b)|(section.0,a,b))).collect::<Vec<_>>();
    if let Some((category,move_focus))=state.settings_jump{
        if let Some((_,target,_))=regions.iter().find(|(c,_,_)|*c==category){
            // ComputedNode records the physical position actually resolved by
            // Bevy layout; ScrollPosition is only a pending logical request.
            // Never use a newer scroll request with older child transforms
            // (e.g. a same-frame native focus/wheel event). Wait one real
            // layout until the requested section is aligned or clamped,
            // then transfer focus; this also keeps its heading on-screen.
            let applied=node.scroll_position.y*scale;
            if let Some(y)=settings_jump_y(applied,top+4./scale,*target,scale,max){
                let epsilon=1.5*scale.max(1.);
                if (y-applied).abs()>epsilon {
                    if (y-offset.0.y).abs()>0.01{offset.0.y=y;}
                    return;
                }
                state.settings_jump=None;
                state.settings_category=category;
                if move_focus&&let Some((first,_))=options::SETTINGS.iter().find(|(s,_)|s.category()==category){
                    state.focus_target=Some(action_key(MenuAction::Change(*first,1)));
                }
            }
        }
        return;
    }
    // Normal wheel, Page Up/Down, Tab and controller focus can also change
    // sections. Honor a visibly focused actual value; if obscured, derive
    // active category from the scrolled section at the top of the viewport.
    if let Some((action,n,t))=focus.get().and_then(|e|controls.get(e).ok())
        && let (MenuAction::Change(setting,_)|MenuAction::Preview(setting))=*action
        && let Some((a,b))=settings_vertical_extent(n,t)
        && a>=top-1.&&b<=bottom+1.{
        if state.settings_category!=setting.category(){state.settings_category=setting.category();}
        return;
    }
    let reference=top+(bottom-top).min(48.)*0.5;
    let visible=regions.iter().filter(|(_,a,b)|*a<bottom&&*b>top)
        .min_by(|(_,a,b),(_,aa,bb)|{
            let d=if reference<*a{*a-reference}else if reference>*b{reference-*b}else{0.};
            let dd=if reference<*aa{*aa-reference}else if reference>*bb{reference-*bb}else{0.};
            d.total_cmp(&dd)
        });
    if let Some((category,_,_))=visible&&state.settings_category!=*category{state.settings_category=*category;}
}
pub(crate) fn selected_settings_category(world:&World)->Option<options::Category>{
    let state=world.get_resource::<MenuState>()?;
    (state.modal==Modal::Settings&&state.binding_page.is_none()&&state.settings_jump.is_none()).then_some(state.settings_category)
}
/// Read-only native-review diagnostics: distinguish queued scroll from the
/// actual resolved layout and actual focus. Contains no personal/profile data.
pub(crate) fn settings_navigation_diagnostic(world:&mut World)->String{
    let Some(state)=world.get_resource::<MenuState>()else{return "menu missing".into()};
    let selected=state.settings_category;
    let pending=state.settings_jump;
    let focus_target=state.focus_target.clone();
    let mode=state.modal;
    let focus=world.get_resource::<InputFocus>().and_then(|f|f.get())
        .and_then(|e|world.get::<WidgetKey>(e)).map(|k|k.0.clone());
    let viewport={
        let mut q=world.query_filtered::<(&ComputedNode,&ScrollPosition,&UiGlobalTransform),With<MenuScroll>>();
        q.single(world).ok().map(|(n,o,t)|(n.size(),n.content_size(),n.scroll_position,o.0,n.inverse_scale_factor(),settings_vertical_extent(n,t)))
    };
    let section={
        let mut q=world.query::<(&SettingsSection,&ComputedNode,&UiGlobalTransform)>();
        q.iter(world).find(|(s,_,_)|s.0==options::Category::Language)
            .map(|(_,n,t)|(n.size(),settings_vertical_extent(n,t)))
    };
    let value={
        let mut q=world.query::<(&MenuAction,&ComputedNode,&UiGlobalTransform)>();
        q.iter(world).find(|(a,_,_)|**a==MenuAction::Change(Setting::Language,1))
            .map(|(_,n,t)|(n.size(),settings_vertical_extent(n,t)))
    };
    format!("modal={mode:?} selected={selected:?} pending={pending:?} focus_target={focus_target:?} focus={focus:?} viewport(size,content,applied,request,scale,extent)={viewport:?} language_section={section:?} language_value={value:?}")
}

#[derive(Resource,Default)]
struct LiveBalanceAvailability{
    visible:bool,
    #[cfg(all(debug_assertions,feature="dev-tools"))]
    stamp:Option<LiveBalanceStamp>,
}
#[cfg(all(debug_assertions,feature="dev-tools"))]
#[derive(Clone,Debug,PartialEq)]
struct LiveBalanceStamp{
    epoch:u64,head:Option<crate::session::mode::RuleRevisionHead>,role:Option<Role>,status:Option<NetStatus>,pending:bool,
}
fn refresh_live_balance_view(world:&mut World){
    #[cfg(not(all(debug_assertions,feature="dev-tools")))]
    let _=world;
    #[cfg(all(debug_assertions,feature="dev-tools"))]
    {
        let pause=world.get_resource::<MenuState>().is_some_and(|s|s.modal==Modal::None)
            && world.get_resource::<State<GameState>>().is_some_and(|s|*s.get()==GameState::Playing)
            && world.get_resource::<InputMode>()==Some(&InputMode::Menu);
        if !pause {world.remove_resource::<LiveBalanceAvailability>();return;}
        let stamp=LiveBalanceStamp{
            epoch:world.get_resource::<crate::session::SnapshotEpoch>().map_or(0,|e|e.0),
            head:crate::session::rules::revision_head(world),role:world.get_resource::<Role>().copied(),
            status:world.get_resource::<NetStatus>().cloned(),pending:world.get_resource::<NetRequests>().is_some_and(|r|!r.0.is_empty()),
        };
        if world.get_resource::<LiveBalanceAvailability>().is_some_and(|a|a.stamp.as_ref()==Some(&stamp)){return;}
        // E197 validates the actual leased dev context, role and confirmed
        // rule head. This only mounts the existing panel; its own handlers
        // recheck authorization on every action. Avoid rebuilding the
        // complete Freeplay draft every rendered frame.
        let visible=super::live_balance::available(world);
        world.insert_resource(LiveBalanceAvailability{visible,stamp:Some(stamp)});
    }
}
#[derive(Resource,Default,PartialEq,Eq)]
struct SandboxAvailability(bool);
fn refresh_sandbox_view(world:&mut World){
    let visible=crate::menu::sandbox::available(world);
    if !visible&&world.get_resource::<MenuState>().is_some_and(|s|s.modal==Modal::SandboxTools){
        let mut state=world.resource_mut::<MenuState>();
        state.modal=Modal::None;
        state.focus_target=Some(action_key(MenuAction::Resume));
    }
    if world.get_resource::<SandboxAvailability>().map(|s|s.0)!=Some(visible){
        world.insert_resource(SandboxAvailability(visible));
    }
}
fn refresh_research_view(world:&mut World){
    let visible=world.get_resource::<MenuState>().is_some_and(|s|s.modal==Modal::Research);
    let campaign=world.contains_resource::<FrozenCampaignProfile>();
    if visible&&!campaign{
        if let Some(mut state)=world.get_resource_mut::<MenuState>(){
            state.modal=Modal::None;
            state.focus_target=Some(action_key(MenuAction::Resume));
        }
    }
    research::refresh_model(world,visible&&campaign);
}

fn rebuild(
    mut commands: Commands,
    mut shown: Local<Option<View>>,
    game: Res<State<GameState>>,
    mode: Res<InputMode>,
    role: Res<Role>,
    status: Res<NetStatus>,
    host: Res<HostInfo>,
    tunnel: Res<HostTunnel>,
    mut state: ResMut<MenuState>,
    prefs: Res<Preferences>,
    save_notice: Res<SaveNotice>,
    inputs: Res<Inputs>,
    focus: Res<InputFocus>,
    widget_keys: Query<(Option<&Field>, &WidgetKey)>,
    roots: Query<Entity, With<MenuRoot>>,
    (scrolls, research_display, research_art, controller,editor,record,ctx,metadata,gallery,join_offer,live_balance,sandbox): (
        Query<&ScrollPosition, With<MenuScroll>>,
        Option<Res<ResearchDisplay>>,
        Option<Res<ResearchArt>>,
        Option<Res<ControllerFrame>>,
        Option<Res<FreeplayEditor>>,Option<Res<crate::session::mode::ModeRecord>>,Option<Res<crate::test_world::Context>>,
        Option<Res<WorldListMetadata>>,Option<Res<super::achievement_gallery::AchievementGallery>>,Option<Res<crate::net::mode_sync::JoinOffer>>,Option<Res<LiveBalanceAvailability>>,Option<Res<SandboxAvailability>>,
    ),
) {
    let main = *game.get() == GameState::Menu;
    let offer_token=join_offer.as_deref().map(|o|o.token);
    if state.join_review_token!=offer_token{state.join_review_token=offer_token;state.join_review_page=0;}
    let production_open=matches!(state.modal,Modal::Production|Modal::Research|Modal::SandboxTools);
    // Hide the entire ordinary menu (including host invite/address fields)
    // while the E187 report owns local input. No invisible live buttons.
    let view = ((main || *mode == InputMode::Menu) && !matches!(state.modal,Modal::Report|Modal::WorldEditor)).then(|| View {
        main,
        role: *role,
        // A live production chart has no connection/invite fields. Their
        // changes must not destroy its focused controls or reset its scroll.
        status: if production_open{NetStatus::Offline}else{status.clone()},
        port: if production_open{None}else{host.port},
        code: if production_open{None}else{host.code.clone()},
        tunnel: if production_open{TunnelStatus::Off}else{tunnel.0.status()},
        notice: if production_open{None}else if state.modal==Modal::Settings{state.notice.clone()}else{state.notice.clone().or_else(|| save_notice.0.clone())},
        can_retry: !production_open&&state.last_attempt.is_some(),
        page: state.page,
        advanced_host: state.advanced_host,
        tunnel_help: state.tunnel_help,
        modal: state.modal,
        prefs: prefs.clone(),
        binding_page: state.binding_page.clone(),
        binding_draft: state
            .binding_page
            .as_ref()
            .and(state.controller_draft.clone()),
        binding_message: state.binding_message.clone(),
        binding_style: state
            .binding_page
            .as_ref()
            .and(controller.as_ref().and_then(|f| f.pad_style)),
        save_preview: state.save_preview.clone(),
        save_problem: state.save_problem.clone(),
        campaign_research:research_display.as_ref().is_some_and(|d|d.explicit_campaign),
        mode_available:editor.is_some(),sandbox_available:crate::game::sandbox::creation_available(ctx.as_deref().unwrap_or_else(||crate::test_world::active())),
        active_mode:record.as_deref().map(crate::session::mode::ModeRecord::mode),mode_eligible:record.as_deref().is_some_and(crate::session::mode::ModeRecord::prospectively_eligible),mode_slots:if main{state.mode_slots.clone()}else{Vec::new()},
        selected_world:active_choice(&state),world_titles:state.world_titles.clone(),legacy_modified:state.legacy_modified,slot_problem:state.slot_problem.clone(),world_metadata:metadata.as_deref().cloned(),gallery_available:gallery.is_some(),
        research_shape: if state.modal==Modal::Research{research_display.as_ref().and_then(|d|d.page.as_ref()).map(ResearchPage::shape_key)}else{None},
        join_offer: if main&&state.page==HomePage::Join&&*status==NetStatus::Connecting{join_offer.as_deref().cloned()}else{None},
        join_review_page:state.join_review_page,
        live_balance_available:live_balance.as_deref().is_some_and(|a|a.visible),
        sandbox_tools_available:sandbox.as_deref().is_some_and(|a|a.0),
    });
    if *shown == view {
        return;
    }
    let animate = match (shown.as_ref(), view.as_ref()) {
        (Some(old), Some(next)) => {
            old.modal != next.modal
                || old.main != next.main
                || old.page != next.page
                || old.binding_page.as_ref().map(std::mem::discriminant)
                    != next.binding_page.as_ref().map(std::mem::discriminant)
        }
        (_, Some(_)) => true,
        _ => false,
    };
    let scroll = if animate {
        ScrollPosition::default()
    } else {
        scrolls.single().cloned().unwrap_or_default()
    };
    shown.clone_from(&view);
    let focused = focus
        .get()
        .and_then(|entity| widget_keys.get(entity).ok())
        .and_then(|(field, _)| field.copied());
    if state.focus_target.is_none() {
        state.focus_target = focus
            .get()
            .and_then(|entity| widget_keys.get(entity).ok())
            .map(|(_, key)| key)
            .filter(|key| key.0.starts_with("menu:") || key.0.starts_with("field:") || key.0.starts_with("production:") || key.0.starts_with("research:"))
            .map(|key| key.0.clone());
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(view) = view else {
        return;
    };
    let preferred = if view.modal != Modal::None {
        action_key(MenuAction::Back)
    } else if view.main {
        match view.page {
            HomePage::Join => {
                if view.status == NetStatus::Connecting {
                    action_key(MenuAction::Back)
                } else {
                    field_key(Field::Address)
                }
            }
            HomePage::Home => action_key(MenuAction::OpenSolo),
            HomePage::Coop => action_key(MenuAction::OpenHost),
            HomePage::Solo|HomePage::Host => view.selected_world.map(|choice|action_key(MenuAction::SelectWorld(choice))).unwrap_or_else(||action_key(MenuAction::OpenCreate)),
            HomePage::CreateSolo|HomePage::CreateHost => field_key(Field::Seed),
        }
    } else {
        action_key(MenuAction::Resume)
    };
    if state.focus_target.is_none() {
        state.focus_target = Some(preferred);
    }
    let dock = view.modal == Modal::None;
    commands
        .spawn((
            Name::new("Menü"),
            MenuRoot,
            TabGroup::modal(),
            GlobalZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: if dock {
                    UiRect::axes(px(14.), px(10.))
                } else {
                    UiRect::default()
                },
                ..default()
            },
            BackgroundColor(if view.main && dock {
                Color::NONE
            } else if dock {
                Color::srgba(0.013, 0.035, 0.055, 0.18)
            } else {
                SHADE
            }),
        ))
        .with_children(|root| {
            // The one existing MenuRoot/TabGroup owns every presentation.
            // Settings needs its wider book to preserve the entire catalog
            // of native controls. Confirmations remain their old layout.
            if dock {
                if view.main&&matches!(view.page,HomePage::Solo|HomePage::Host){
                    cozy::worlds_book(root,scroll,&view,|panel|worlds_screen(panel,&view,&inputs,focused,animate));
                    return;
                }
                if view.main&&matches!(view.page,HomePage::CreateSolo|HomePage::CreateHost){
                    cozy::create_book(root,scroll,&view,|panel|create_screen(panel,&view,&inputs,focused,animate));
                    return;
                }
                cozy::book_shell(root, scroll, |panel| {
                    if view.main {
                        main_menu(panel, &view, &inputs, focused, animate);
                    } else {
                        pause_menu(panel, &view);
                    }
                });
                return;
            }
            if view.modal==Modal::Gallery {
                cozy::research_book(root,scroll,|panel|{button(panel,tr(&view,"Zurück","Back"),MenuAction::Back);super::achievement_gallery::mount(panel);});
                return;
            }
            if view.modal == Modal::Research {
                cozy::research_book(root,scroll,|panel|{
                    button(panel,tr(&view,"Zurück","Back"),MenuAction::Back);
                    if let Some(page)=research_display.as_ref().and_then(|d|d.page.as_ref()) {
                        research::build_tree(panel,page,view.prefs.language,research_art.as_deref(),None);
                    }
                });
                return;
            }
            if view.modal == Modal::SandboxTools {
                cozy::book_shell(root,scroll,|panel|{
                    button(panel,tr(&view,"Zurück","Back"),MenuAction::Back);
                    crate::menu::sandbox::mount(panel);
                });
                return;
            }
            if view.modal == Modal::Production {
                cozy::book_shell(root,scroll,|panel|{
                    // Reachable immediately on small screens; Escape returns
                    // to Pause, never sends Resume or private network fields.
                    button(panel,tr(&view,"Zurück","Back"),MenuAction::Back);
                    production::mount_page(panel,view.role,view.prefs.language);
                });
                return;
            }
            if view.modal == Modal::Settings {
                cozy::settings_book(root, scroll, &view);
                return;
            }
            if view.modal==Modal::RenameWorld{
                cozy::book_shell(root,scroll,|panel|rename_world_screen(panel,&view,&inputs,focused));
                return;
            }
            let (shell, fill, border) = theme::surface_node();
            root.spawn((
                ShellPanel,
                MenuScroll,
                ScrollArea,
                scroll,
                shell,
                fill,
                border,
                BoxShadow::new(
                    Color::srgba(0., 0., 0., 0.4),
                    px(0.),
                    px(8.),
                    px(1.),
                    px(32.),
                ),
            ))
            .with_children(|panel| match view.modal {
                Modal::Settings => unreachable!("settings has one expanded book shell"),
                Modal::RenameWorld => unreachable!("rename has one book shell"),
                Modal::Production => unreachable!("production has one book shell"),
                Modal::SandboxTools => unreachable!("sandbox has one book shell"),
                Modal::Research => unreachable!("research has one book shell"),
                Modal::Gallery => unreachable!("gallery has one book shell"),
                Modal::Report | Modal::WorldEditor => {}, // exclusive external modal

                Modal::ConfirmSave => confirm_menu(
                    panel, &view,
                    tr(&view,"Spielstand ersetzen?","Replace saved game?"),
                    tr(&view,"Der vorhandene lokale Spielstand wird durch den aktuellen Stand ersetzt.","The existing local save is replaced by the current state."),
                    MenuAction::SaveNow,
                ),
                Modal::ConfirmLeave => confirm_menu(
                    panel, &view,
                    tr(&view,"Runde verlassen?","Leave game?"),
                    if view.role == Role::Host {
                        tr(&view,"Der Mitspieler wird getrennt. Nur ein gespeicherter Stand bleibt erhalten.","The other player disconnects. Only a saved state is retained.")
                    } else if view.role == Role::Guest {
                        tr(&view,"Die Runde des Hosts läuft ohne dich weiter.","The host's game continues without you.")
                    } else {
                        tr(&view,"Nicht gespeicherter Fortschritt geht verloren.","Unsaved progress is lost.")
                    },
                    MenuAction::LeaveNow,
                ),
                Modal::None => unreachable!("ordinary pages have one book shell"),
            });
        });
}

fn stage(
    parent: &mut ChildSpawnerCommands,
    node: Node,
    animate: bool,
    stage: u8,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let mut group = parent.spawn(node);
    if animate {
        group.insert(Entrance::new(stage));
    }
    if stage == 0 {
        group.insert(BorderColor::all(theme::WARM));
    }
    group.with_children(content);
}
fn main_menu(
    panel: &mut ChildSpawnerCommands,
    view: &View,
    inputs: &Inputs,
    focused: Option<Field>,
    animate: bool,
) {
    match view.page {
        HomePage::Home => home_screen(panel, view, animate),
        HomePage::Solo | HomePage::Host => worlds_screen(panel, view, inputs, focused, animate),
        HomePage::Coop => coop_screen(panel, view, animate),
        HomePage::CreateSolo|HomePage::CreateHost => create_screen(panel,view,inputs,focused,animate),
        HomePage::Join => join_screen(panel, view, inputs, focused, animate),
    }
}
fn station_header(
    panel: &mut ChildSpawnerCommands,
    animate: bool,
    heading: &str,
    sub: &str,
    caption: &str,
    show_heater: bool,
) {
    stage(
        panel,
        Node {
            width: percent(100.),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(8.),
            row_gap: px(4.),
            padding: UiRect {
                left: px(16.),
                ..default()
            },
            border: UiRect {
                left: px(4.),
                ..default()
            },
            ..default()
        },
        animate,
        0,
        |hero| {
            hero.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.,
                    // Reserve the title's entire real text column before
                    // laying out Glütchen. At small viewport/high UiScale
                    // the mascot wraps rather than covering the title.
                    flex_basis: if show_heater { px(260.) } else { Val::Auto },
                    min_width: px(0.),
                    max_width: percent(100.),
                    row_gap: px(4.),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|copy| {
                copy.spawn((
                    Node {
                        column_gap: px(4.),
                        row_gap: px(3.),
                        align_items: AlignItems::Center,
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|line| {
                    for i in 0..4 {
                        line.spawn((
                            Node {
                                width: px(13.),
                                height: px(4.),
                                flex_shrink: 0.,
                                ..default()
                            },
                            BackgroundColor(if i == 0 { theme::WARM } else { theme::ICE }),
                            Pickable::IGNORE,
                        ));
                    }
                    theme::label(line, caption, TypeRole::Overline);
                });
                theme::label(copy, heading, TypeRole::Display);
                theme::label(copy, sub, TypeRole::Body);
            });
            if show_heater {
                // Keep the existing animated 96px mascot as a real separate
                // flex item. No absolute positioning over the letters and
                // no temporary shrink while the existing atlas is loading.
                hero.spawn((
                    Node {
                        width: px(96.),
                        height: px(96.),
                        flex_shrink: 0.,
                        margin: UiRect {
                            left: Val::Auto,
                            ..default()
                        },
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_child(crate::menu::heater::slot(
                    crate::menu::heater::Placement::Home,
                    96.,
                ));
            }
        },
    );
}

fn tr<'a>(view: &View, de: &'a str, en: &'a str) -> &'a str {
    view.prefs.language.text(de, en)
}
fn mode_label(view:&View,mode:crate::session::mode::WorldMode)->&'static str{
    use crate::session::mode::WorldMode::*;
    match mode{Campaign=>tr(view,"Kampagne","Campaign"),Freeplay=>tr(view,"Freeplay","Freeplay"),Sandbox=>tr(view,"Sandbox","Sandbox")}
}

fn home_screen(panel: &mut ChildSpawnerCommands, view: &View, animate: bool) {
    station_header(panel,animate,"EISPLANET",tr(view,home::SUBTITLE,"Explore. Thaw. Together."),tr(view,"FELDBUCH · BEREIT","FIELDBOOK · READY"),true);
    notice(panel,view);
    wide_button(panel,tr(view,"Einzelspieler","Singleplayer"),MenuAction::OpenSolo,ButtonStyle::Primary);
    wide_button(panel,tr(view,"Koop","Multiplayer"),MenuAction::OpenCoop,ButtonStyle::Primary);
    if view.gallery_available {wide_button(panel,tr(view,"Erfolge","Achievements"),MenuAction::Gallery,ButtonStyle::Secondary);}
    row(panel,|row|{
        button(row,tr(view,"Einstellungen","Settings"),MenuAction::Options);
        button(row,tr(view,"Beenden","Quit"),MenuAction::Quit);
    });
    button_with_style(panel,tr(view,"Lokaler Fehlerbericht","Local issue report"),MenuAction::Report,ButtonStyle::Quiet);
    theme::label(panel,format!("{} · TAB / ENTER",playtest_report::build_label()),TypeRole::Caption);
}
fn coop_screen(panel:&mut ChildSpawnerCommands,view:&View,animate:bool){
    station_header(panel,animate,tr(view,"Koop","Multiplayer"),tr(view,"Eine gemeinsame Welt für zwei Spieler.","One shared world for two players."),tr(view,"FUNKSTATION","RADIO STATION"),false);
    wide_button(panel,tr(view,"Eigene Welt hosten","Host your world"),MenuAction::OpenHost,ButtonStyle::Primary);
    wide_button(panel,tr(view,"Einladung einlösen","Join a friend"),MenuAction::OpenJoin,ButtonStyle::Secondary);
    cozy::postcard(panel,cozy::Picture::Radio);
    button_with_style(panel,tr(view,"Zurück","Back"),MenuAction::Back,ButtonStyle::Quiet);
}
fn modified_label(view:&View, stamp:Option<SystemTime>)->String{
    let Some(stamp)=stamp else{return tr(view,"Zeitpunkt unbekannt","Time unknown").into()};
    let Ok(age)=SystemTime::now().duration_since(stamp) else{return tr(view,"Zeitpunkt unbekannt","Time unknown").into()};
    if age.as_secs()<60{return tr(view,"Gerade gespeichert","Saved just now").into();}
    let (count,unit)=if age.as_secs()<3600{(age.as_secs()/60,"min")}else if age.as_secs()<86400{(age.as_secs()/3600,"h")}else{(age.as_secs()/86400,tr(view,"Tage","days"))};
    if view.prefs.language==crate::preferences::LocalLanguage::De{format!("Gespeichert vor {count} {unit}")}else{format!("Saved {count} {unit} ago")}
}
fn worlds_screen(panel:&mut ChildSpawnerCommands,view:&View,inputs:&Inputs,focused:Option<Field>,animate:bool){
    let host=view.page.hosting();
    station_header(panel,animate,if host{tr(view,"Welt hosten","Host a world")}else{tr(view,"Einzelspieler","Singleplayer")},tr(view,"Wähle eine Welt oder erstelle eine neue.","Choose a world or create a new one."),tr(view,"GESPEICHERTE WELTEN","SAVED WORLDS"),false);
    if view.status==NetStatus::Connecting{
        theme::status(panel,tr(view,"VERBINDUNG WIRD AUFGEBAUT","CONNECTING"),tr(view,"Bitte warten oder abbrechen.","Please wait or cancel."),false);
        return;
    }
    if let NetStatus::Lost(cause)=&view.status{
        theme::status(panel,tr(view,"START FEHLGESCHLAGEN","START FAILED"),super::locale::legacy_notice(view.prefs.language,cause),true);
    }
    notice(panel,view);
    if let Some(problem)=&view.slot_problem{theme::status(panel,tr(view,"WELTENLISTE NICHT LESBAR","WORLD LIST UNAVAILABLE"),super::locale::legacy_notice(view.prefs.language,problem),true);}
    if let Some(problem)=&view.save_problem{theme::status(panel,tr(view,"ALTSPIELSTAND NICHT LADBAR","LEGACY SAVE UNAVAILABLE"),super::locale::legacy_notice(view.prefs.language,problem),true);}
    if host{
        button_with_style(panel,if view.advanced_host{tr(view,"Port-Einstellungen −","Port settings −")}else{tr(view,"Port-Einstellungen +","Port settings +")},MenuAction::AdvancedHost,ButtonStyle::Quiet);
        if view.advanced_host{panel.spawn(theme::section_node()).with_children(|section|{
            field(section,tr(view,"Lokaler Port","Local port"),Field::Port,inputs,focused);
            theme::label(section,tr(view,"0 wählt einen freien Port. Die echte Einladung erscheint nach dem Hoststart im Spielmenü.","0 picks a free port. The actual invitation appears in the in-game menu after hosting."),TypeRole::Caption);
        });}
    }
    if view.mode_slots.is_empty()&&view.save_preview.is_none(){
        theme::label(panel,tr(view,"Noch keine gespeicherte Welt.","No saved worlds yet."),TypeRole::Body);
    }
    for entry in &view.mode_slots{
        let choice=WorldChoice::Explicit(entry.slot);
        let metadata=view.world_metadata.as_ref().and_then(|m|m.for_entry(entry));
        let title=view.world_titles.display(entry.slot).or_else(||metadata.and_then(|m|m.name.as_deref()).filter(|n|!n.trim().is_empty())).map(str::to_owned)
            .unwrap_or_else(||default_world_title(view,entry.slot));
        // A missing verified preview is not a percentage; the actual Save
        // envelope does not contain a cheap authoritative progress measure.
        let progress=metadata.and_then(|m|m.freed_basis_points).filter(|v|*v<=10_000).map(|v|{
            let number=format!("{:.1}",v as f64/100.);
            let number=if view.prefs.language==crate::preferences::LocalLanguage::De{number.replace('.',",")}else{number};
            format!("{number} % {}",tr(view,"aufgetaut","thawed"))
        });
        let summary=format!("{} · {}",mode_label(view,entry.slot.mode),modified_label(view,entry.modified));
        let selected=view.selected_world==Some(choice);
        panel.spawn(theme::section_node()).with_children(|row|{
            if entry.available{wide_button(row,&title,MenuAction::SelectWorld(choice),if selected{ButtonStyle::Selected}else{ButtonStyle::Secondary});}
            else {disabled_button(row,&title);}
            theme::label(row,summary,TypeRole::Caption);
            if entry.available{
                if let Some(progress)=progress{theme::label(row,progress,TypeRole::Caption);}
                if selected{button_with_style(row,tr(view,"Welt umbenennen","Rename world"),MenuAction::RenameWorld(entry.slot),ButtonStyle::Quiet);}
            }else{theme::label(row,tr(view,"Spielstand nicht lesbar","Save unavailable"),TypeRole::Caption);}
        });
    }
    if view.save_preview.is_some(){
        panel.spawn(theme::section_node()).with_children(|row|{
            wide_button(row,tr(view,"Früherer Spielstand","Legacy saved game"),MenuAction::SelectWorld(WorldChoice::Legacy),if view.selected_world==Some(WorldChoice::Legacy){ButtonStyle::Selected}else{ButtonStyle::Secondary});
            theme::label(row,format!("{} · {}",tr(view,"Älteres Speicherformat","Older save format"),modified_label(view,view.legacy_modified)),TypeRole::Caption);
        });
    }
}
fn default_world_title(view:&View,slot:crate::save::ModeSlot)->String{
    use crate::session::mode::WorldMode::*;
    let base=match slot.mode{Campaign=>tr(view,"Kampagnenwelt","Campaign world"),Freeplay=>tr(view,"Freie Welt","Freeplay world"),Sandbox=>tr(view,"Sandbox-Welt","Sandbox world")};
    let similar=view.mode_slots.iter().filter(|e|e.slot.mode==slot.mode).collect::<Vec<_>>();
    // This is a list ordinal, not a purported saved name or identity. A
    // locally chosen alias takes precedence and remains stable across sorting.
    if similar.len()>1{
        let index=similar.iter().position(|e|e.slot==slot).unwrap_or(0)+1;
        format!("{base} {index}")
    }else{base.into()}
}
fn rename_world_screen(panel:&mut ChildSpawnerCommands,view:&View,inputs:&Inputs,focused:Option<Field>){
    station_header(panel,false,tr(view,"Welt umbenennen","Rename world"),tr(view,"Nur der sichtbare Name ändert sich.","Only the displayed name changes."),tr(view,"FELDBUCH · WELTNAME","FIELDBOOK · WORLD NAME"),false);
    notice(panel,view);
    theme::label(panel,tr(view,"Der Spielstand und seine Regeln bleiben unverändert. Der Name gilt nur auf diesem Gerät.","The save and its rules remain unchanged. The name is local to this device."),TypeRole::Caption);
    field(panel,tr(view,"Weltname (leer = Standardname)","World name (blank = default)"),Field::WorldTitle,inputs,focused);
    theme::label(panel,tr(view,"Bis zu 32 Zeichen. Testwelt-Namen gelten nur in diesem Lauf.","Up to 32 characters. Test-world names apply only to this run."),TypeRole::Caption);
    wide_button(panel,tr(view,"Name übernehmen","Save name"),MenuAction::ApplyWorldTitle,ButtonStyle::Primary);
    button_with_style(panel,tr(view,"Abbrechen","Cancel"),MenuAction::Back,ButtonStyle::Quiet);
}
fn worlds_footer(panel:&mut ChildSpawnerCommands,view:&View){
    let host=view.page.hosting();
    if view.status==NetStatus::Connecting{button(panel,tr(view,"Abbrechen","Cancel"),MenuAction::Back);return;}
    if let Some(choice)=view.selected_world{
        let action=match (host,choice){(true,WorldChoice::Legacy)=>MenuAction::LoadHost,(false,WorldChoice::Legacy)=>MenuAction::LoadSolo,(true,WorldChoice::Explicit(slot))=>MenuAction::LoadModeHost(slot),(false,WorldChoice::Explicit(slot))=>MenuAction::LoadModeSolo(slot)};
        wide_button(panel,if host{tr(view,"Ausgewählte Welt hosten","Host selected world")}else{tr(view,"Ausgewählte Welt spielen","Play selected world")},action,ButtonStyle::Primary);
    }
    wide_button(panel,tr(view,"Neue Welt erstellen","Create new world"),MenuAction::OpenCreate,ButtonStyle::Secondary);
    button_with_style(panel,tr(view,"Zurück","Back"),MenuAction::Back,ButtonStyle::Quiet);
}
fn create_screen(panel:&mut ChildSpawnerCommands,view:&View,inputs:&Inputs,focused:Option<Field>,animate:bool){
    let host=view.page.hosting();
    station_header(panel,animate,tr(view,"Neue Welt","New world"),tr(view,"Wähle die Spielregeln. Erst die bestätigte Aktion startet die neue Welt.","Choose the rules. Only a deliberate action starts the new world."),tr(view,"WELTERSTELLUNG","WORLD CREATION"),false);
    if view.status==NetStatus::Connecting{theme::status(panel,tr(view,"HOST WIRD GESTARTET","STARTING HOST"),tr(view,"Bitte warten oder abbrechen.","Please wait or cancel."),false);return;}
    if let NetStatus::Lost(cause)=&view.status{theme::status(panel,tr(view,"START FEHLGESCHLAGEN","START FAILED"),super::locale::legacy_notice(view.prefs.language,cause),true);}
    notice(panel,view);
    if view.mode_available{
        panel.spawn((ResponsiveGroup{min_column_width:330.},ResponsiveGroup::node())).with_children(|fields|{
            field(fields,tr(view,"Weltname (optional · 32 Zeichen)","World name (optional · 32 characters)"),Field::WorldTitle,inputs,focused);
            field(fields,tr(view,"Seed (leer = zufällig)","Seed (blank = random)"),Field::Seed,inputs,focused);
        });
    }else if !host{
        field(panel,tr(view,"Seed (leer = zufällig)","Seed (blank = random)"),Field::Seed,inputs,focused);
    }
    if host{field(panel,tr(view,"Lokaler Port","Local port"),Field::Port,inputs,focused);}
    if view.mode_available{
        // Same native actions, responsive cards instead of three oversized
        // full-width cards hiding the last action behind the bottom cover.
        panel.spawn((ResponsiveGroup{min_column_width:380.},ResponsiveGroup::node())).with_children(|panel|{
        panel.spawn(theme::section_node()).with_children(|card|{
            theme::label(card,tr(view,"Kampagne","Campaign"),TypeRole::Heading);
            theme::label(card,tr(view,"Offizielle feste Regeln; Erfolge nur bei bestätigter Kampagnenberechtigung.","Fixed official rules; achievements only with confirmed campaign eligibility."),TypeRole::Caption);
            wide_button(card,if host{tr(view,"Kampagne hosten","Host campaign")}else{tr(view,"Kampagne starten","Start campaign")},if host{MenuAction::CampaignHost}else{MenuAction::CampaignSolo},ButtonStyle::Primary);
        });
        panel.spawn(theme::section_node()).with_children(|card|{
            theme::label(card,tr(view,"Freeplay","Freeplay"),TypeRole::Heading);
            theme::label(card,tr(view,"Eigene Weltregeln und Planetenvorschau; keine Erfolge.","Custom rules and planet preview; no achievements."),TypeRole::Caption);
            wide_button(card,tr(view,"Weltregeln einstellen","Configure world rules"),if host{MenuAction::FreeplayHost}else{MenuAction::FreeplaySolo},ButtonStyle::Secondary);
        });
        panel.spawn(theme::section_node()).with_children(|card|{
            theme::label(card,"Sandbox",TypeRole::Heading);
            theme::label(card,tr(view,"Isolierte Testwelt ohne Erfolge. Nur mit markiertem Testprofil.","Isolated test world without achievements. Requires a marked test profile."),TypeRole::Caption);
            if view.sandbox_available{wide_button(card,tr(view,"Sandbox einrichten","Configure sandbox"),if host{MenuAction::SandboxHost}else{MenuAction::SandboxSolo},ButtonStyle::Secondary);}else{disabled_button(card,tr(view,"Sandbox nicht verfügbar","Sandbox unavailable"));}
        });
        });
    }else{
        wide_button(panel,tr(view,"Neue Runde starten","Start new game"),if host{MenuAction::Host}else{MenuAction::Solo},ButtonStyle::Primary);
    }
}
const JOIN_DIFF_PAGE:usize=6;
fn join_rules_card(panel:&mut ChildSpawnerCommands,view:&View,offer:&crate::net::mode_sync::JoinOffer){
    let r=&offer.review;
    panel.spawn(theme::section_node()).with_children(|c|{
        theme::label(c,tr(view,"GEPRÜFTE HOSTREGELN","VERIFIED HOST RULES"),TypeRole::Overline);
        theme::label(c,r.mode.map(|m|mode_label(view,m)).unwrap_or(tr(view,"Unbekannter Modus","Unknown mode")),TypeRole::Heading);
        theme::label(c,format!("Seed {} · {} · {}",offer.seed,offer.radius,offer.generator),TypeRole::Caption);
        if let Some(head)=r.head{theme::label(c,format!("{} {} · {} {} · Tick {}",tr(view,"Profilformat","Rules format"),r.profile_version.unwrap_or(0),tr(view,"Revision","Revision"),head.revision,head.effective_tick),TypeRole::Caption);}
        theme::label(c,if r.eligible{tr(view,"Erfolge bei bestätigter Kampagne möglich","Achievements available in eligible campaign")}else{tr(view,"Erfolge dauerhaft gesperrt","Achievements permanently locked")},TypeRole::Metric);
        if !r.locks.is_empty(){
            use crate::session::mode::LockReason::*;
            let reasons=r.locks.iter().map(|r|match r{
                Freeplay=>tr(view,"Freeplay","Freeplay"),CustomRules=>tr(view,"Eigene Regeln","Custom rules"),Sandbox=>"Sandbox",Review=>tr(view,"Testwelt","Review"),Demo=>"Demo",LegacyOrigin=>tr(view,"Altspielstand","Legacy origin"),UnknownOrigin=>tr(view,"Unbekannte Herkunft","Unknown origin"),Copy=>tr(view,"Weltkopie","World copy"),UnknownProfile=>tr(view,"Unbekanntes Regelprofil","Unknown profile"),UnverifiedPrestige=>tr(view,"Nicht bestätigtes Prestige","Unverified prestige"),
            }).collect::<Vec<_>>().join(" · ");
            theme::label(c,reasons,TypeRole::Caption);
        }
        if offer.comparison_available{
            let n=r.differences.len();let max_page=n.saturating_sub(1)/JOIN_DIFF_PAGE;
            let page=view.join_review_page.min(max_page);theme::label(c,format!("{}: {} · {} {}/{}",tr(view,"Abweichungen zur lokalen Datei","Differences from local file"),n,tr(view,"Seite","Page"),page+1,max_page+1),TypeRole::Caption);
            if n==0{theme::label(c,tr(view,"Keine abweichenden konfigurierten Regeln.","No differing configured rules."),TypeRole::Caption);}
            for change in r.differences.iter().skip(page*JOIN_DIFF_PAGE).take(JOIN_DIFF_PAGE){
                theme::label(c,&change.key,TypeRole::Caption);
                theme::label(c,format!("{} {}  →  {} {}",tr(view,"Lokal:","Local:"),change.local,tr(view,"Host:","Host:"),change.host),TypeRole::Caption);
            }
            if max_page>0{row(c,|r|{
                if page>0{button(r,tr(view,"Vorherige","Previous"),MenuAction::JoinRulesPage(offer.token,-1));}
                if page<max_page{button(r,tr(view,"Weitere","Next"),MenuAction::JoinRulesPage(offer.token,1));}
            });}
        }else{theme::label(c,tr(view,"Lokale Vergleichsdatei fehlt oder ist nicht gültig. Das bestätigte Hostprofil bleibt die einzige Spielregelquelle.","The local comparison file is absent or invalid. The verified host profile remains the only source of game rules."),TypeRole::Caption);}
        theme::label(c,tr(view,"Dein lokales Profil wird nicht überschrieben; die Welt öffnet erst nach dieser Bestätigung.","Your local profile is not overwritten; the world opens only after this confirmation."),TypeRole::Caption);
        wide_button(c,tr(view,"Hostregeln akzeptieren und beitreten","Accept host rules and join"),MenuAction::AcceptJoinRules(offer.token),ButtonStyle::Primary);
    });
}
fn join_screen(
    panel: &mut ChildSpawnerCommands,
    view: &View,
    inputs: &Inputs,
    focused: Option<Field>,
    animate: bool,
) {
    station_header(
        panel,
        animate,
        tr(view, "Einladung", "Invitation"),
        tr(
            view,
            "Mit einem Freund dieselbe Welt auftauen.",
            "Thaw the same world with a friend.",
        ),
        tr(view, "03 / EINLADUNG · GAST", "03 / INVITATION · GUEST"),
        false,
    );
    if view.status == NetStatus::Connecting {
        if let Some(offer)=view.join_offer.as_ref(){
            join_rules_card(panel,view,offer);
            wide_button(panel,tr(view,"Abbrechen","Cancel"),MenuAction::Back,ButtonStyle::Quiet);
            return;
        }
        theme::status(
            panel,
            tr(view, "VERBINDUNG WIRD AUFGEBAUT", "CONNECTING"),
            tr(
                view,
                "Die Eingaben bleiben beim Abbrechen und bei einem Fehler erhalten.",
                "Your entries are kept if you cancel or the connection fails.",
            ),
            false,
        );
        wide_button(
            panel,
            tr(view, "Abbrechen", "Cancel"),
            MenuAction::Back,
            ButtonStyle::Quiet,
        );
        return;
    }
    if let NetStatus::Lost(cause) = &view.status {
        theme::status(
            panel,
            tr(view, "VERBINDUNG FEHLGESCHLAGEN", "CONNECTION FAILED"),
            super::locale::legacy_notice(view.prefs.language,cause),
            true,
        );
    }
    notice(panel, view);
    theme::label(
        panel,
        tr(
            view,
            "Komplette Einladung kopiert? In das Adressfeld klicken und Strg+V drücken. Adresse und Code werden zusammen übernommen.",
            "Copied the whole invitation? Click the address field and press Ctrl+V. Address and code are filled together.",
        ),
        TypeRole::Caption,
    );
    field(
        panel,
        tr(
            view,
            "Adresse / komplette Einladung",
            "Address / full invitation",
        ),
        Field::Address,
        inputs,
        focused,
    );
    field(
        panel,
        tr(view, "Einladungscode", "Invite code"),
        Field::Code,
        inputs,
        focused,
    );
    wide_button(
        panel,
        if matches!(view.status, NetStatus::Lost(_)) {
            tr(view, "Erneut verbinden", "Reconnect")
        } else {
            tr(view, "Beitreten", "Join")
        },
        MenuAction::Join,
        ButtonStyle::Primary,
    );
    row(panel, |row| {
        button_with_style(
            row,
            tr(view, "Zurück", "Back"),
            MenuAction::Back,
            ButtonStyle::Quiet,
        );
        theme::label(
            row,
            tr(view, "TAB  FELD WECHSELN", "TAB  CHANGE FIELD"),
            TypeRole::Overline,
        );
    });
}

fn pause_menu(panel: &mut ChildSpawnerCommands, view: &View) {
    panel
        .spawn(Node {
            width: percent(100.),
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(8.),
            ..default()
        })
        .with_children(|header| {
            header
                .spawn(Node {
                    flex_grow: 1.,
                    flex_basis: px(220.),
                    max_width: percent(100.),
                    min_width: px(0.),
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|copy| {
                    theme::label(
                        copy,
                        tr(view, "04 / FELDBUCH · PAUSE", "04 / FIELDBOOK · PAUSE"),
                        TypeRole::Overline,
                    );
                    theme::label(copy, tr(view, "Pause", "Pause"), TypeRole::Display);
                });
            header.spawn(crate::menu::heater::slot(
                crate::menu::heater::Placement::Pause,
                72.,
            ));
        });
    let (text, color) = match (&view.status, view.role) {
        (_, Role::Solo) => (tr(view, "Solo-Runde", "Solo game").to_string(), DIM),
        (NetStatus::Offline, _) => (tr(view, "Nicht verbunden", "Not connected").into(), DIM),
        (NetStatus::Waiting, _) => (
            tr(
                view,
                "Wartet auf den Mitspieler",
                "Waiting for another player",
            )
            .into(),
            DIM,
        ),
        (NetStatus::Connecting, _) => (
            tr(view, "Verbindung wird aufgebaut …", "Connecting …").into(),
            DIM,
        ),
        (NetStatus::Connected, Role::Host) => (
            tr(view, "Mitspieler verbunden", "Partner connected").into(),
            palette::ACCENT_TEAL,
        ),
        (NetStatus::Connected, _) => (
            tr(view, "Mit dem Host verbunden", "Connected to host").into(),
            palette::ACCENT_TEAL,
        ),
        (NetStatus::Lost(cause), _) => (
            format!("{}: {}",tr(view,"Verbindung unterbrochen","Connection lost"),super::locale::legacy_notice(view.prefs.language,cause)),
            WARNING,
        ),
    };
    label(panel, text, 17., color);
    wide_button(panel,tr(view,"Fortsetzen","Resume"),MenuAction::Resume,ButtonStyle::Primary);
    wide_button(panel,tr(view,"Einstellungen","Settings"),MenuAction::Options,ButtonStyle::Secondary);
    if view.role==Role::Guest&&matches!(view.status,NetStatus::Lost(_)){
        wide_button(panel,tr(view,"Erneut verbinden","Reconnect"),MenuAction::Retry,ButtonStyle::Primary);
        if view.active_mode==Some(crate::session::mode::WorldMode::Sandbox){
            theme::label(panel,tr(view,
                "Wenn der Host die Testwelt zurückgesetzt hat: alte Runde verlassen, dann im Hauptmenü mit seiner neuen Einladung beitreten und die Weltregeln bestätigen. Erneut verbinden behält absichtlich dieselbe alte Welt bei.",
                "If the host reset the test world: leave this old game, then join with the new invitation in the main menu and confirm the world rules. Reconnect intentionally retains the same old world."
            ),TypeRole::Caption);
        }
    }
    if view.role!=Role::Guest {
        wide_button(panel,tr(view,"Spielstand speichern","Save game"),MenuAction::Save,ButtonStyle::Secondary);
        theme::label(panel,tr(view,"Warte auf die Speicherbestätigung, bevor du die Runde verlässt.","Wait for the save confirmation before leaving the game."),TypeRole::Caption);
    }
    wide_button(panel,if view.role==Role::Guest{tr(view,"Verbindung trennen","Disconnect")}else{tr(view,"Runde verlassen","Leave game")},MenuAction::Leave,ButtonStyle::Danger);
    row(panel,|row|{
        button(row,tr(view,"Produktionsjournal","Production journal"),MenuAction::Production);
        if view.campaign_research{button(row,tr(view,"Forschung","Research"),MenuAction::Research);}
        if view.gallery_available{button(row,tr(view,"Erfolge","Achievements"),MenuAction::Gallery);}
        if view.sandbox_tools_available{button(row,tr(view,"Sandbox-Werkstatt","Sandbox workshop"),MenuAction::SandboxTools);}
    });
    if let Some(mode)=view.active_mode{
        theme::label(panel,format!("{} · {}",mode_label(view,mode),if view.mode_eligible{tr(view,"offizielles Regelprofil","official rules profile")}else{tr(view,"Erfolge gesperrt","achievements locked")}),TypeRole::Caption);
        if view.mode_available{button(panel,tr(view,"Weltprofil ansehen","View world profile"),MenuAction::WorldProfile);}
    }else if view.mode_available{theme::label(panel,tr(view,"Altspielstand / nicht bestätigter Modus · Erfolge gesperrt","Legacy / unverified mode · achievements locked"),TypeRole::Caption);}

    #[cfg(all(debug_assertions,feature="dev-tools"))]
    if view.live_balance_available{super::live_balance::mount(panel);}
    cozy::postcard(panel, if view.role == Role::Solo {
        cozy::Picture::Camp
    } else {
        cozy::Picture::Radio
    });
    if view.role == Role::Host {
        host_section(panel, view);
    }
    if view.role != Role::Solo {
        label(
            panel,
            tr(
                view,
                "Koop läuft im Menü weiter.",
                "Co-op continues while this menu is open.",
            ),
            14.,
            widgets::WARM,
        );
    }
    button_with_style(
        panel,
        tr(view, "Lokaler Fehlerbericht", "Local issue report"),
        MenuAction::Report,
        ButtonStyle::Quiet,
    );
    notice(panel, view);
    label(panel, tr(view, "Tasten", "Controls"), 18., widgets::ICE);
    let controls=tr(
            view,
            KEYS_HELP,
            "WASD: walk and drive · Shift sprint · Mouse look · Left mouse tool · Wheel or 1–9 select tool\nE enter/exit · B shop · M map · G confirm placement · X cancel placement · H assign robot/helper\nVehicle: Space heat tool · R/F up/down · Q flight/hover",
        );
    let controls=if view.prefs.walk_layout==crate::preferences::WalkLayout::Arrows {controls.replace("WASD",tr(view,"Pfeiltasten","Arrow keys"))}else{controls.to_owned()};
    label(panel,controls,14.,DIM);
    theme::label(
        panel,
        tr(
            view,
            "F10: Fotomodus zu Fuß; F10 / Esc zurück.",
            "F10: photo mode on foot; F10 / Esc returns.",
        ),
        TypeRole::Caption,
    );
}

fn host_section(panel: &mut ChildSpawnerCommands, view: &View) {
    panel.spawn(theme::section_node()).with_children(|invite| {
        theme::label(invite,tr(view, "KOOP / EINLADUNG", "CO-OP / INVITATION"),TypeRole::Overline);
        let code=view.code.as_deref().unwrap_or(tr(view, "abgelaufen", "expired"));
        theme::label(invite,format!("CODE  {code}"),TypeRole::Metric);
        let online=matches!(view.tunnel,TunnelStatus::Running(_));
        match &view.tunnel {
            TunnelStatus::Running(address)=>{theme::label(invite,tr(view, "Online-Verbindung bereit", "Online connection ready"),TypeRole::Body);theme::label(invite,address.clone(),TypeRole::Metric);}
            TunnelStatus::Missing=>theme::status(invite,tr(view, "CLOUDFLARED FEHLT", "CLOUDFLARED MISSING"),tr(view, "Du kannst lokal weiterspielen oder das Hilfsprogramm installieren und erneut starten.", "Keep playing locally or install the helper and try again."),true),
            TunnelStatus::Failed(cause)|TunnelStatus::Ended(cause)=>theme::status(invite,tr(view, "TUNNEL NICHT VERFÜGBAR", "TUNNEL UNAVAILABLE"),format!("{cause} · {}",tr(view,"Die alte Online-Adresse gilt nicht mehr.","The previous online address no longer applies.")),true),
            TunnelStatus::Starting=>theme::label(invite,tr(view, "Tunnel wird gestartet …", "Starting tunnel …"),TypeRole::Body),
            TunnelStatus::Off=>theme::label(invite,tr(view, "Lokal: nur auf diesem Rechner. Für einen zweiten Rechner den Online-Tunnel starten.", "Local: this computer only. To use a second computer, start the online tunnel."),TypeRole::Caption),
        }
        if view.port.is_some()&&view.code.is_some(){wide_button(invite,if online{tr(view, "Online-Einladung kopieren", "Copy online invitation")}else{tr(view, "Lokale Einladung kopieren", "Copy local invitation")},MenuAction::CopyBoth,ButtonStyle::Primary);}else{disabled_button(invite,tr(view, "Kein gültiger Einladungscode", "No valid invitation"));}
        row(invite,|row| {
            if matches!(view.tunnel,TunnelStatus::Starting|TunnelStatus::Running(_)){button(row,tr(view, "Tunnel stoppen", "Stop tunnel"),MenuAction::TunnelStop);}else if view.port.is_some(){button(row,if matches!(view.tunnel,TunnelStatus::Missing|TunnelStatus::Failed(_)|TunnelStatus::Ended(_)){tr(view, "Tunnel erneut starten", "Restart tunnel")}else{tr(view, "Online-Tunnel starten", "Start online tunnel")},MenuAction::TunnelStart);}
            button(row,tr(view, "Neuen Code erstellen", "Create new code"),MenuAction::NewInvite);
        });
        let failed=matches!(view.tunnel,TunnelStatus::Missing|TunnelStatus::Failed(_)|TunnelStatus::Ended(_));
        button_with_style(invite,if view.tunnel_help{tr(view, "Hilfe ausblenden", "Hide help")}else{tr(view, "Verbindungshilfe +", "Connection help +")},MenuAction::ToggleTunnelHelp,ButtonStyle::Quiet);
        if view.tunnel_help||failed {
            if let Some(port)=view.port {theme::label(invite,format!("{}: 127.0.0.1:{port}",tr(view,"Lokale Adresse","Local address")),TypeRole::Metric);}
            theme::label(invite,tr(view,TUNNEL_HELP,"Online play: install Cloudflare cloudflared once, then start the tunnel here. Share address and code only privately with your partner; the address expires when the tunnel stops."),TypeRole::Caption);
            row(invite,|row| {if view.port.is_some(){button(row,tr(view, "Nur Adresse kopieren", "Copy address only"),MenuAction::CopyAddress);}if view.code.is_some(){button(row,tr(view, "Nur Code kopieren", "Copy code only"),MenuAction::CopyCode);}});
        }
    });
}

fn confirm_menu(
    panel: &mut ChildSpawnerCommands,
    view: &View,
    title: &str,
    text: &str,
    action: MenuAction,
) {
    theme::label(
        panel,
        tr(view, "SICHERHEITSABFRAGE", "CONFIRMATION"),
        TypeRole::Overline,
    );
    theme::label(panel, title, TypeRole::Display);
    theme::status(
        panel,
        tr(view, "BITTE BESTÄTIGEN", "PLEASE CONFIRM"),
        text,
        true,
    );
    row(panel, |row| {
        button(row, tr(view, "Abbrechen", "Cancel"), MenuAction::Back);
        button_with_style(
            row,
            tr(view, "Bestätigen", "Confirm"),
            action,
            ButtonStyle::Danger,
        );
    });
}
fn settings_header(panel: &mut ChildSpawnerCommands, view: &View) {
    panel
        .spawn(Node {
            width: percent(100.),
            align_items: AlignItems::Center,
            column_gap: px(8.),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|line| {
            cozy::settings_icon(line);
            theme::label(
                line,
                tr(
                    view,
                    "03 / FELDBUCH · LOKALE OPTIONEN",
                    "03 / FIELDBOOK · LOCAL OPTIONS",
                ),
                TypeRole::Overline,
            );
        });
    theme::label(
        panel,
        tr(view, "Einstellungen", "Settings"),
        TypeRole::Display,
    );
    label(
        panel,
        tr(
            view,
            "Nur lokal · Lautstärke-Vorschau sofort · Abbrechen stellt alte Werte wieder her.",
            "Local only · volume preview is immediate · Cancel restores previous settings.",
        ),
        14.,
        DIM,
    );
    // Actual native Activate/Tab route. There is still just one preferences
    // transaction and one scrolling catalogue, with a fixed six-tab index.
    panel.spawn(Node{width:percent(100.),flex_shrink:0.,flex_wrap:FlexWrap::Wrap,
        align_items:AlignItems::Center,column_gap:px(5.),row_gap:px(4.),..default()}).with_children(|tabs|{
        for category in options::Category::ALL{
            let action=MenuAction::SettingsCategory(category);
            tabs.spawn((Button,action,WidgetKey(action_key(action)),SettingsJumpTab(category),TabIndex(0),
                theme::button_node(ButtonStyle::Quiet))).with_children(|tab|{
                tab.spawn((SettingsSelectedDot(category),Name::new("Selected settings category"),
                    Node{width:px(8.),height:px(8.),flex_shrink:0.,border_radius:BorderRadius::MAX,..default()},
                    BackgroundColor(Color::srgb_u8(23,61,66)),Visibility::Hidden,Pickable::IGNORE));
                theme::button_content(tab,category.tab(view.prefs.language),None,ButtonStyle::Quiet);
            });
        }
    });
}

fn settings_sections(panel: &mut ChildSpawnerCommands, view: &View) {
    for category in options::Category::ALL {
        panel.spawn((SettingsSection(category),Node{width:percent(100.),min_width:px(0.),
            flex_direction:FlexDirection::Column,row_gap:px(6.),flex_shrink:0.,..default()})).with_children(|panel|{
        let heading=category.title(view.prefs.language);
        theme::label_color(panel, heading, TypeRole::Overline, theme::WARM);
        if category == options::Category::Cockpit {
            theme::label(panel, tr(view,
                "Je Fahrzeug einstellbar. Der Augenpunkt bleibt in der geprüften Kabine; das Sichtfeld kann bei sehr breiten Fenstern sicher begrenzt werden.",
                "Adjust each vehicle separately. The eye stays within the verified cabin; very wide displays may safely limit the field of view."), TypeRole::Caption);
        }
        panel
            .spawn((
                ResponsiveGroup {
                    min_column_width: cozy::SETTINGS_GRID_MIN,
                },
                ResponsiveGroup::node(),
            ))
            .with_children(|grid| {
                for (setting, _) in options::SETTINGS.iter().filter(|(s,_)|s.category()==category) {
                    grid.spawn(cozy::settings_card()).with_children(|item| {
                        cozy::settings_title(item, setting.title(&view.prefs));
                        if let Some(volume) = setting.volume(&view.prefs) {
                            cozy::volume_bar(item, *setting, volume);
                        }
                        row(item, |row| {
                            theme::label(row, setting.value(&view.prefs), TypeRole::Metric);
                            if setting.reset_action() {
                                button_with_style(row, tr(view, "Zurücksetzen", "Reset"),
                                    MenuAction::Change(*setting, 1), ButtonStyle::Secondary);
                            } else if let Some(enabled) = setting.enabled(&view.prefs) {
                                button_with_style(
                                    row,
                                    if enabled {
                                        tr(view, "Ausschalten", "Turn off")
                                    } else {
                                        tr(view, "Einschalten", "Turn on")
                                    },
                                    MenuAction::Change(*setting, 1),
                                    if enabled {
                                        ButtonStyle::Selected
                                    } else {
                                        ButtonStyle::Secondary
                                    },
                                );
                            } else {
                                button(row, "-", MenuAction::Change(*setting, -1));
                                button(row, "+", MenuAction::Change(*setting, 1));
                            }
                            if setting.preview().is_some() {
                                button_with_style(
                                    row,
                                    tr(view, "Anhören  >", "Preview  >"),
                                    MenuAction::Preview(*setting),
                                    ButtonStyle::Quiet,
                                );
                            }
                        });
                    });
                }
            });
        });
    }
    theme::label(
        panel,
        tr(
            view,
            "Tastaturpreset ändert die Bewegungsbelegung. Controller aktiviert die Spiel- und Menüaktionen. Steuerkreuz: Auswahl / Werte, Schultertasten: seitenweise scrollen. Fotomodus zu Fuß: F10, zurück F10/Esc.",
            "The keyboard preset changes movement keys. Controller enables gameplay and menu actions. D-pad: select / adjust values, shoulder buttons: page scroll. Photo mode on foot: F10, return with F10/Esc.",
        ),
        TypeRole::Caption,
    );
}

fn binding_header(panel: &mut ChildSpawnerCommands, view: &View) {
    row(panel, |line| {
        cozy::settings_icon(line);
        theme::label_color(
            line,
            tr(view, "06 / EINGABE · CONTROLLER", "06 / INPUT · CONTROLLER"),
            TypeRole::Overline,
            theme::WARM,
        );
    });
    theme::label(
        panel,
        tr(view, "Controllerbelegung", "Controller bindings"),
        TypeRole::Display,
    );
    theme::label(
        panel,
        tr(
            view,
            "Entwurf – aktive Belegung bleibt bis zum Übernehmen in den Einstellungen erhalten.",
            "Draft – active bindings remain unchanged until you Apply in Settings.",
        ),
        TypeRole::Caption,
    );
}
fn binding_slot_name(view: &View, alt: Alternative) -> &'static str {
    match alt {
        Alternative::Primary => tr(view, "Primär", "Primary"),
        Alternative::Secondary => tr(view, "Alternativ", "Alternate"),
    }
}
fn binding_body(panel: &mut ChildSpawnerCommands, view: &View) {
    let Some(page) = view.binding_page.as_ref() else {
        return;
    };
    let Some(draft) = view.binding_draft.as_ref() else {
        return;
    };
    let style = view.binding_style.unwrap_or_default();
    let action_name = |a| options::controller_action_title(a, view.prefs.language);
    match page {
        BindingPage::List => {
            theme::label(
                panel,
                tr(
                    view,
                    "Wähle eine Taste, lasse alle Tasten los und drücke die gewünschte neue Taste. Konflikte werden vor dem Übernehmen angezeigt. Jede Aktion behält mindestens eine Taste.",
                    "Choose a button slot, release all buttons, then press the new button. Conflicts are shown before confirmation. Every action must keep at least one button.",
                ),
                TypeRole::Body,
            );
            theme::label_color(
                panel,
                tr(
                    view,
                    "AKTIONEN · PRIMÄR / ALTERNATIV",
                    "ACTIONS · PRIMARY / ALTERNATE",
                ),
                TypeRole::Overline,
                theme::WARM,
            );
            panel
                .spawn((
                    ResponsiveGroup {
                        min_column_width: cozy::SETTINGS_GRID_MIN,
                    },
                    ResponsiveGroup::node(),
                ))
                .with_children(|grid| {
                    for action in ControlAction::ALL {
                        let pair = draft.binding(action);
                        grid.spawn(cozy::settings_card()).with_children(|item| {
                            cozy::settings_title(item, action_name(action));
                            for alt in Alternative::ALL {
                                let at = alt.index();
                                let current = pair[at].map(|b| b.symbol(style)).unwrap_or(tr(
                                    view,
                                    "Nicht belegt",
                                    "Unassigned",
                                ));
                                row(item, |buttons| {
                                    button(
                                        buttons,
                                        &format!("{} · {current}", binding_slot_name(view, alt)),
                                        MenuAction::BindCapture(action, alt),
                                    );
                                    if pair[at].is_some() && pair[1 - at].is_some() {
                                        button_with_style(
                                            buttons,
                                            tr(view, "Entfernen", "Remove"),
                                            MenuAction::BindClear(action, alt),
                                            ButtonStyle::Quiet,
                                        );
                                    }
                                });
                            }
                        });
                    }
                });
        }
        BindingPage::Listening(action, alt) => {
            theme::label_color(
                panel,
                tr(view, "WARTE AUF CONTROLLER", "WAITING FOR CONTROLLER"),
                TypeRole::Overline,
                theme::WARM,
            );
            theme::label(
                panel,
                format!(
                    "{} · {}",
                    action_name(*action),
                    binding_slot_name(view, *alt)
                ),
                TypeRole::Display,
            );
            theme::status(
                panel,
                tr(view, "TASTE DRÜCKEN", "PRESS A BUTTON"),
                if view.binding_style.is_some() {
                    tr(view,"Alle Tasten und Sticks loslassen, dann genau eine gewünschte Taste drücken. Auch Zurück und Bestätigen sind belegbar.","Release all buttons and sticks, then press exactly one desired button. Back and Activate can also be assigned.").to_owned()
                } else {
                    tr(
                        view,
                        "Controller verbinden, alle Tasten loslassen und eine neue Taste drücken.",
                        "Connect a controller, release all buttons and press a new button.",
                    )
                    .to_owned()
                },
                false,
            );
            theme::label(
                panel,
                tr(
                    view,
                    "Abbruch per Escape, Maus oder nach der Tastenwahl mit deiner bisherigen Zurück-Taste.",
                    "Cancel with Escape, mouse, or with your existing Back button after choosing a button.",
                ),
                TypeRole::Caption,
            );
        }
        BindingPage::Confirm(offer) => {
            theme::label(
                panel,
                format!(
                    "{} · {} → {}",
                    action_name(offer.action),
                    binding_slot_name(view, offer.alternative),
                    offer.button.symbol(style)
                ),
                TypeRole::Display,
            );
            if offer.conflicts.is_empty() {
                theme::status(
                    panel,
                    tr(view, "KEIN KONFLIKT", "NO CONFLICT"),
                    tr(
                        view,
                        "Mit Übernehmen wird nur der Entwurf verändert.",
                        "Confirm updates only the draft.",
                    )
                    .to_owned(),
                    false,
                );
            } else {
                let conflicts = offer
                    .conflicts
                    .iter()
                    .map(|(a, alt)| {
                        format!("{} · {}", action_name(*a), binding_slot_name(view, *alt))
                    })
                    .collect::<Vec<_>>()
                    .join(
                        "
",
                    );
                theme::status(
                    panel,
                    tr(view, "TASTENKONFLIKT", "BINDING CONFLICT"),
                    conflicts,
                    true,
                );
                if offer.proposal.is_some() {
                    theme::label(
                        panel,
                        tr(
                            view,
                            "Sicherer Tausch: beide Belegungen werden gemeinsam geändert. Kein Duplikat und keine Aktion ohne Taste.",
                            "Safe swap: both bindings change together. No duplicate and no action left without a button.",
                        ),
                        TypeRole::Body,
                    );
                } else {
                    theme::label(
                        panel,
                        tr(
                            view,
                            "Dieser Tausch ist nicht möglich: mehrere aktive Kontexte oder eine nötige Taste würden kollidieren. Abbrechen und eine andere Taste wählen.",
                            "This swap is unavailable: multiple active contexts or a required button would conflict. Cancel and choose another button.",
                        ),
                        TypeRole::Body,
                    );
                }
            }
        }
    }
}
fn binding_footer(panel: &mut ChildSpawnerCommands, view: &View) {
    if let Some(message) = view.binding_message.as_ref() {
        theme::label(panel, message, TypeRole::Caption);
    }
    match view.binding_page.as_ref() {
        Some(BindingPage::List) => row(panel, |buttons| {
            button(
                buttons,
                tr(view, "Zurück zu Einstellungen", "Back to settings"),
                MenuAction::Back,
            );
            button_with_style(
                buttons,
                tr(view, "Standardbelegung", "Defaults"),
                MenuAction::BindReset,
                ButtonStyle::Secondary,
            );
        }),
        Some(BindingPage::Listening(..)) => row(panel, |buttons| {
            button(
                buttons,
                tr(view, "Abbrechen", "Cancel capture"),
                MenuAction::BindCancel,
            );
        }),
        Some(BindingPage::Confirm(offer)) => row(panel, |buttons| {
            button(
                buttons,
                tr(view, "Abbrechen", "Cancel"),
                MenuAction::BindCancel,
            );
            if offer.proposal.is_some() {
                button_with_style(
                    buttons,
                    if offer.conflicts.is_empty() {
                        tr(view, "Übernehmen", "Confirm")
                    } else {
                        tr(view, "Tauschen", "Swap")
                    },
                    MenuAction::BindAccept,
                    ButtonStyle::Primary,
                );
            }
        }),
        None => {}
    }
}
fn settings_footer(panel: &mut ChildSpawnerCommands, view: &View) {
    // A real save error stays close to the actual Apply/Cancel buttons,
    // irrespective of the current ScrollArea position.
    notice(panel, view);
    row(panel, |row| {
        button(
            row,
            tr(view, "Controllerbelegung", "Controller bindings"),
            MenuAction::Bindings,
        );
        button(row, tr(view, "Abbrechen", "Cancel"), MenuAction::Back);
        button(
            row,
            tr(view, "Übernehmen", "Apply"),
            MenuAction::ApplyOptions,
        );
    });
}

fn notice(panel: &mut ChildSpawnerCommands, view: &View) {
    if let Some(text) = &view.notice {
        let success = text == "Kopiert."
            || text == "Einstellungen gespeichert."
            || text.starts_with("Spielstand gespeichert:");
        theme::status(
            panel,
            if success {
                tr(view,"BESTÄTIGT","CONFIRMED")
            } else {
                tr(view, "HINWEIS / EINGABE PRÜFEN", "NOTICE / CHECK INPUT")
            },
            if text == "Einstellungen gespeichert." {
                tr(view, "Einstellungen gespeichert.", "Settings saved.").to_owned()
            } else {
                super::locale::legacy_notice(view.prefs.language,text)
            },
            !success,
        );
    }
}

fn label(parent: &mut ChildSpawnerCommands, text: impl Into<String>, size: f32, color: Color) {
    let role = if size >= 20. {
        TypeRole::Heading
    } else if size <= 14. {
        TypeRole::Caption
    } else {
        TypeRole::Body
    };
    theme::label_color(parent, text, role, color);
}
fn row(parent: &mut ChildSpawnerCommands, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent.spawn(theme::row_node()).with_children(content);
}
fn button(parent: &mut ChildSpawnerCommands, text: &str, action: MenuAction) {
    let style = match action {
        MenuAction::Solo | MenuAction::LoadSolo | MenuAction::Resume | MenuAction::ApplyOptions => {
            ButtonStyle::Primary
        }
        MenuAction::Quit | MenuAction::Back => ButtonStyle::Quiet,
        MenuAction::Leave | MenuAction::LeaveNow => ButtonStyle::Danger,
        _ => ButtonStyle::Secondary,
    };
    button_with_style(parent, text, action, style);
}
fn button_with_style(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    action: MenuAction,
    style: ButtonStyle,
) {
    let glyph = match action {
        MenuAction::Back => Some("<"),
        MenuAction::Solo
        | MenuAction::LoadSolo
        | MenuAction::Resume
        | MenuAction::Host
        | MenuAction::Join
        | MenuAction::ApplyOptions
        | MenuAction::Retry => Some(">"),
        MenuAction::Options => Some("+"),
        _ => None,
    };
    parent
        .spawn((
            Button,
            action,
            WidgetKey(action_key(action)),
            TabIndex(0),
            theme::button_node(style),
        ))
        .with_children(|button| theme::button_content(button, text, glyph, style));
}
fn wide_button(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    action: MenuAction,
    style: ButtonStyle,
) {
    let (mut node, fill, border, styled, hovered) = theme::button_node(style);
    node.width = percent(100.);
    node.min_height = px(48.);
    node.flex_shrink = 0.;
    parent
        .spawn((
            Button,
            action,
            WidgetKey(action_key(action)),
            TabIndex(0),
            node,
            fill,
            border,
            styled,
            hovered,
        ))
        .with_children(|button| theme::button_content(button, text, Some(">"), style));
}
fn disabled_button(parent: &mut ChildSpawnerCommands, text: &str) {
    parent
        .spawn((
            Button,
            InteractionDisabled,
            theme::button_node(ButtonStyle::Secondary),
        ))
        .with_children(|button| {
            theme::button_content(button, text, Some("-"), ButtonStyle::Secondary)
        });
}
fn field(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    field: Field,
    inputs: &Inputs,
    focused: Option<Field>,
) {
    parent
        .spawn(Node {
            width: percent(100.),
            min_width: px(0.),
            flex_direction: FlexDirection::Column,
            row_gap: px(4.),
            ..default()
        })
        .with_children(|group| {
            theme::label(group, text, TypeRole::Caption);
            let (width, max) = match field {
                Field::Port => (px(132.), 5),
                Field::Address => (percent(100.), 200),
                Field::Code => (px(208.), 16),
                Field::Seed => (percent(100.), 20),
                Field::WorldTitle => (percent(100.), world_titles::MAX_CHARS),
            };
            let mut input = group.spawn((
                TextInput,
                EditableText {
                    max_characters: Some(max),
                    ..EditableText::new(inputs.get(field))
                },
                TextCursorStyle::default(),
                TextLayout::no_wrap(),
                TextFont::from_font_size(17.),
                TextColor(theme::INK),
                TypeRole::Metric,
                field,
                WidgetKey(field_key(field)),
                TabIndex(0),
                theme::field_node(width),
            ));
            if focused == Some(field) {
                input.insert(AutoFocus);
            }
        });
}

fn restore_focus(
    mut state: ResMut<MenuState>,
    mut focus: ResMut<InputFocus>,
    keys: Query<(Entity, &WidgetKey), Without<InteractionDisabled>>,
) {
    if state.modal==Modal::WorldEditor{return}
    if let Some(target) = state.focus_target.take() {
        let desired = keys
            .iter()
            .find(|(_, key)| key.0 == target)
            .map(|(e, _)| e)
            .or_else(|| {
                [
                    MenuAction::Back,
                    MenuAction::CampaignSolo,MenuAction::CampaignHost,MenuAction::FreeplaySolo,MenuAction::FreeplayHost,
                    MenuAction::OpenSolo,
                    MenuAction::OpenCoop,
                    MenuAction::OpenCreate,
                    MenuAction::OpenHost,
                    MenuAction::OpenJoin,
                    MenuAction::LoadSolo,
                    MenuAction::Solo,
                    MenuAction::Resume,
                    MenuAction::Leave,
                ]
                .into_iter()
                .find_map(|action| {
                    keys.iter()
                        .find(|(_, key)| key.0 == action_key(action))
                        .map(|(e, _)| e)
                })
            });
        if let Some(entity) = desired {
            focus.set(entity, FocusCause::Navigated);
        }
    }
}
/// Incomplete invitation/port is not a silent action. Native hit testing and
/// keyboard order agree on disabled state; Enter from input still provides a
/// concrete validation message if attempted before the fields are valid.
fn update_availability(
    mut commands: Commands,
    inputs: Res<Inputs>,
    buttons: Query<(Entity, &MenuAction, Has<InteractionDisabled>)>,
    mut fields: Query<(&Field, Option<&mut StyledField>, Option<&mut cozy::FieldSkin>)>,
) {
    for (field, style, cozy_style) in &mut fields {
        let invalid = match field {
            Field::Port => inputs.port().is_err(),
            Field::Seed => inputs.seed().is_err(),
            Field::WorldTitle => world_titles::normalize(&inputs.title).is_err(),
            Field::Address => {
                !inputs.address.trim().is_empty()
                    && crate::net::transport::checked_address(&inputs.address).is_err()
            }
            Field::Code => {
                !inputs.code.trim().is_empty()
                    && crate::net::transport::checked_code(&inputs.code).is_err()
            }
        };
        if let Some(mut style) = style {
            style.invalid = invalid;
        }
        if let Some(mut style) = cozy_style {
            style.invalid = invalid;
        }
    }
    for (entity, action, disabled) in &buttons {
        let unavailable = match action {
            MenuAction::Join => inputs.join().is_err(),
            MenuAction::Host=>inputs.port().is_err()||inputs.seed().is_err(),
            MenuAction::CampaignHost|MenuAction::FreeplayHost|MenuAction::SandboxHost=>inputs.port().is_err()||inputs.seed().is_err()||world_titles::normalize(&inputs.title).is_err(),
            MenuAction::LoadHost|MenuAction::LoadModeHost(_)=>inputs.port().is_err(),
            MenuAction::Solo=>inputs.seed().is_err(),
            MenuAction::CampaignSolo|MenuAction::FreeplaySolo|MenuAction::SandboxSolo=>inputs.seed().is_err()||world_titles::normalize(&inputs.title).is_err(),
            MenuAction::ApplyWorldTitle=>world_titles::normalize(&inputs.title).is_err(),
            _ => false,
        };
        if disabled != unavailable {
            let mut e = commands.entity(entity);
            if unavailable {
                e.insert(InteractionDisabled).remove::<TabIndex>();
            } else {
                e.remove::<InteractionDisabled>().insert(TabIndex(0));
            }
        }
    }
}

// E191: actual Core Fieldbook skin. No Studio plugin, duplicate state,
// camera, input observer, or second transaction path.
mod cozy {
    use super::*;
    use bevy::{
        picking::hover::Hovered,
        sprite::{BorderRect, TextureSlicer},
        ui::{Pressed, VisualBox},
    };

    const PAPER: Color = Color::srgb_u8(255, 241, 207);
    const INK: Color = Color::srgb_u8(23, 61, 66);
    const SECONDARY: Color = Color::srgb_u8(54, 85, 81);
    const RUST: Color = Color::srgb_u8(131, 57, 38);
    const MINT: Color = Color::srgb_u8(213, 232, 217);
    const APRICOT: Color = Color::srgb_u8(245, 178, 114);
    const ERROR_PAPER: Color = Color::srgb_u8(254, 226, 203);
    const DISABLED: Color = Color::srgb_u8(224, 222, 203);
    const DISABLED_INK: Color = Color::srgb_u8(83, 91, 82);

    // Explicit, closed runtime set. Decorative Studio experiments, other
    // screens' art and the animated heater are intentionally not loaded here.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[repr(usize)]
    pub(super) enum Picture {
        Book,
        Primary,
        Rest,
        Hot,
        Down,
        Disabled,
        Focus,
        Error,
        Solo,
        Duo,
        Settings,
        Back,
        Radio,
        Camp,
    }
    pub(super) const ASSETS: [&str; 14] = [
        "studio/cozy/menus/fieldbook.png",
        "studio/cozy/menus/button-primary.png",
        "studio/cozy/menus/button-rest.png",
        "studio/cozy/menus/button-hot.png",
        "studio/cozy/menus/button-down.png",
        "studio/cozy/menus/button-disabled.png",
        "studio/cozy/menus/focus-ring.png",
        "studio/cozy/menus/error-ring.png",
        "studio/cozy/menus/icon-solo.png",
        "studio/cozy/menus/icon-duo.png",
        "studio/cozy/menus/icon-settings.png",
        "studio/cozy/menus/icon-back.png",
        "studio/cozy/menus/postcard-radio.png",
        "studio/cozy/menus/postcard-camp.png",
    ];

    #[derive(Resource, Clone, Default)]
    pub(super) struct Art([Handle<Image>; ASSETS.len()]);
    impl Art {
        fn handle(&self, picture: Picture) -> Handle<Image> {
            self.0[picture as usize].clone()
        }
        fn ready(&self, server: Option<&AssetServer>, picture: Picture) -> bool {
            server.is_some_and(|s| s.is_loaded_with_dependencies(self.0[picture as usize].id()))
        }
        fn image(&self, picture: Picture) -> ImageNode {
            let mode = match picture {
                Picture::Primary
                | Picture::Rest
                | Picture::Hot
                | Picture::Down
                | Picture::Disabled
                | Picture::Focus
                | Picture::Error => {
                    // Preserve drawn ends/corners of the 440×72 master even
                    // in narrow inline actions and the 132px Port field.
                    NodeImageMode::Sliced(TextureSlicer {
                        border: BorderRect::axes(19., 12.),
                        ..default()
                    })
                }
                _ => NodeImageMode::Stretch,
            };
            ImageNode::new(self.handle(picture))
                .with_mode(mode)
                .with_visual_box(VisualBox::BorderBox)
        }
    }
    pub(super) fn load_art(server: Option<Res<AssetServer>>, mut art: ResMut<Art>) {
        if let Some(server) = server {
            for (handle, path) in art.0.iter_mut().zip(ASSETS) {
                *handle = server.load(path);
            }
        }
        // AssetServer reports missing files; readable local color fallbacks
        // below remain usable while loading or if an asset is damaged.
    }

    #[derive(Component)]
    pub(super) struct Book;
    #[derive(Component)]
    pub(super) struct SettingsBook;
    #[derive(Component)]
    struct ResearchBook;
    #[derive(Component)]
    struct CreateBook;
    #[derive(Component)]
    struct CreateFooter;
    #[derive(Component)]
    struct SettingsHeader;
    #[derive(Component)]
    struct SettingsFooter;
    #[derive(Component)]
    struct SettingTitle;
    #[derive(Component, Clone, Copy)]
    struct VolumeFill(Setting);
    #[derive(Component, Clone, Copy)]
    pub(super) struct ButtonSkin(ButtonStyle);
    #[derive(Component, Clone, Copy)]
    pub(super) struct FieldSkin {
        pub(super) invalid: bool,
    }
    #[derive(Component, Clone, Copy)]
    struct Illustration(Picture);
    #[derive(Component, Clone, Copy)]
    pub(super) struct Ring {
        target: Entity,
        picture: Picture,
    }

    pub(super) fn book_shell(
        root: &mut ChildSpawnerCommands,
        scroll: ScrollPosition,
        content: impl FnOnce(&mut ChildSpawnerCommands),
    ) { book_shell_width(root,scroll,560.,false,None,None,content); }
    pub(super) fn research_book(root:&mut ChildSpawnerCommands,scroll:ScrollPosition,content:impl FnOnce(&mut ChildSpawnerCommands)){
        book_shell_width(root,scroll,1080.,true,None,None,content);
    }
    pub(super) fn worlds_book(root:&mut ChildSpawnerCommands,scroll:ScrollPosition,view:&View,content:impl FnOnce(&mut ChildSpawnerCommands)){
        book_shell_width(root,scroll,560.,false,Some(view),None,content);
    }
    pub(super) fn create_book(root:&mut ChildSpawnerCommands,scroll:ScrollPosition,view:&View,content:impl FnOnce(&mut ChildSpawnerCommands)){
        book_shell_width(root,scroll,960.,false,None,Some(view),content);
    }
    fn book_shell_width(root:&mut ChildSpawnerCommands,scroll:ScrollPosition,width:f32,research:bool,worlds:Option<&View>,create:Option<&View>,content:impl FnOnce(&mut ChildSpawnerCommands)){
        // The existing WidgetsPlugin computes the shell bounds from Lunex.
        // Art is fixed to this non-scrolling cover; only the real inner
        // content scrolls. A zoomed/small window or a long error cannot bury
        // the last action behind the bottom paper edge.
        let mut book=root.spawn((
            Name::new(if research{"Feldbuch · Forschung"}else if create.is_some(){"Feldbuch · Welterstellung"}else{"Feldbuch · Core-Sitzungsmenü"}),
            Book,
            ShellPanel,
            Node {
                width: px(width),
                max_width: px(width),
                height: px(680.),
                max_height: percent(100.),
                min_width: px(0.),
                min_height: px(0.),
                padding: UiRect {
                    // CSS/Taffy percent paddings resolve against the
                    // *containing* viewport width, not this 560px book.
                    // On 1280x720 that ate >270px of the paper. These insets
                    // match the book art in logical pixels at its max size,
                    // and remain bounded even on ultrawide screens.
                    left: px(70.),
                    right: px(58.),
                    top: px(35.),
                    bottom: px(35.),
                },
                flex_direction: FlexDirection::Column,
                flex_shrink: 1.,
                ..default()
            },
            BackgroundColor(PAPER),
        ));
        if research{book.insert(ResearchBook);}
        if create.is_some(){book.insert(CreateBook);}
        book.with_children(|book| {
            book.spawn((
                Name::new("Feldbuch · scrollbarer Inhalt"),
                MenuScroll,
                ScrollArea,
                scroll,
                Node {
                    width: percent(100.),
                    min_width: px(0.),
                    min_height: px(0.),
                    flex_grow: 1.,
                    flex_shrink: 1.,
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    row_gap: px(12.),
                    // Room for an ink focus outline; clipping is at the
                    // paper interior, not at a label's first glyph.
                    padding: px(4.).all(),
                    ..default()
                },
            ))
            .with_children(content);
            if let Some(view)=worlds {
                book.spawn((Name::new("Feldbuch · feste Weltaktionen"),WorldListFooter,Node{
                    width:percent(100.),flex_shrink:0.,flex_direction:FlexDirection::Column,row_gap:px(5.),padding:px(4.).all(),..default()
                })).with_children(|footer|worlds_footer(footer,view));
            }
            if let Some(view)=create{
                book.spawn((Name::new("Feldbuch · feste Zurück-Aktion"),CreateFooter,Node{
                    width:percent(100.),flex_shrink:0.,flex_direction:FlexDirection::Column,
                    border:UiRect{top:px(1.),..default()},padding:px(4.).all(),..default()
                },BorderColor::all(theme::MUTED))).with_children(|footer|{
                    button_with_style(footer,if view.status==NetStatus::Connecting{tr(view,"Abbrechen","Cancel")}else{tr(view,"Zurück","Back")},MenuAction::Back,ButtonStyle::Quiet);
                });
            }
        });
    }

    // WidgetsPlugin computes ResponsiveGroup columns from the Lunex *inner*
    // bounds (50px inside ShellPanel). The book removes 128px of binding
    // and paper inset plus 8px of scroll padding. A 410px group threshold
    // therefore allows two actual cards >=360px wide and one on narrow or
    // enlarged-UI viewports. No viewport-dependent game state.
    pub(super) const SETTINGS_GRID_MIN: f32 = 410.;

    pub(super) fn settings_book(root: &mut ChildSpawnerCommands, scroll: ScrollPosition, view: &View) {
        root.spawn((
            Name::new("Feldbuch · lokale Einstellungen"),
            Book,
            SettingsBook,
            ShellPanel,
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
        ))
        .with_children(|book| {
            book.spawn((
                Name::new("Feldbuch · fester Einstellungskopf"),
                SettingsHeader,
                Node {
                    width: percent(100.),
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.,
                    row_gap: px(3.),
                    padding: UiRect::axes(px(4.), px(0.)),
                    ..default()
                },
            ))
            .with_children(|header| {
                if view.binding_page.is_some() {
                    binding_header(header, view)
                } else {
                    settings_header(header, view)
                }
            });
            // One real scrolling content section. Only the settings entries
            // scroll. The native keyboard focus follows their existing
            // WidgetKeys, and fixed title/footer are never clipped by it.
            book.spawn((
                Name::new("Feldbuch · Einstellungsliste"),
                MenuScroll,
                ScrollArea,
                scroll,
                Node {
                    width: percent(100.),
                    min_width: px(0.),
                    min_height: px(0.),
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    flex_shrink: 1.,
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    row_gap: px(10.),
                    padding: px(4.).all(),
                    ..default()
                },
            ))
            .with_children(|body| {
                if view.binding_page.is_some() {
                    binding_body(body, view)
                } else {
                    settings_sections(body, view)
                }
            });
            book.spawn((
                Name::new("Feldbuch · feste Übernahme/Abbrechen"),
                SettingsFooter,
                Node {
                    width: percent(100.),
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.,
                    row_gap: px(6.),
                    border: UiRect {
                        top: px(1.),
                        ..default()
                    },
                    padding: UiRect {
                        left: px(4.),
                        right: px(4.),
                        top: px(6.),
                        ..default()
                    },
                    ..default()
                },
                BorderColor::all(theme::MUTED),
            ))
            .with_children(|footer| {
                if view.binding_page.is_some() {
                    binding_footer(footer, view)
                } else {
                    settings_footer(footer, view)
                }
            });
        });
    }

    pub(super) fn settings_icon(parent: &mut ChildSpawnerCommands) {
        parent.spawn((
            Illustration(Picture::Settings),
            Pickable::IGNORE,
            Node {
                width: px(28.),
                height: px(28.),
                flex_shrink: 0.,
                ..default()
            },
        ));
    }
    pub(super) fn settings_title(parent: &mut ChildSpawnerCommands, title: &str) {
        parent.spawn((
            Text::new(title),
            TextFont::from_font_size(18.),
            TextColor(theme::INK),
            TypeRole::Heading,
            SettingTitle,
            Pickable::IGNORE,
        ));
    }
    pub(super) fn settings_card() -> (Node, BorderColor) {
        // Paper stays visible between/beneath controls. The fine chapter
        // rules are ink, not broad dark console rectangles.
        (
            Node {
                width: percent(100.),
                min_width: px(0.),
                flex_direction: FlexDirection::Column,
                row_gap: px(6.),
                padding: UiRect::axes(px(10.), px(8.)),
                border: UiRect {
                    bottom: px(1.),
                    ..default()
                },
                ..default()
            },
            BorderColor::all(theme::MUTED),
        )
    }
    pub(super) fn volume_bar(parent: &mut ChildSpawnerCommands, setting: Setting, volume: f32) {
        // The meter reads the same live Preferences as the actual +/- and
        // preview. No second slider/transaction or independent gain state.
        parent
            .spawn((
                Node {
                    width: percent(100.),
                    height: px(8.),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::px(3., 3., 3., 3.),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(238, 221, 185)),
                BorderColor::all(theme::MUTED),
                Pickable::IGNORE,
            ))
            .with_child((
                VolumeFill(setting),
                Node {
                    width: percent(volume.clamp(0., 1.) * 100.),
                    height: percent(100.),
                    ..default()
                },
                BackgroundColor(SECONDARY),
                Pickable::IGNORE,
            ));
    }

    pub(super) fn postcard(parent: &mut ChildSpawnerCommands, picture: Picture) {
        parent.spawn((
            Name::new("Feldbuch · Vignette"),
            Illustration(picture),
            Pickable::IGNORE,
            Node {
                width: px(360.),
                max_width: percent(100.),
                aspect_ratio: Some(438. / 123.),
                flex_shrink: 0.,
                ..default()
            },
        ));
    }
    fn ink_for(old: Color) -> Color {
        if old == theme::DANGER || old == theme::WARM {
            RUST
        } else if old == theme::MUTED || old == theme::ICE || old == palette::ACCENT_TEAL {
            SECONDARY
        } else {
            INK
        }
    }
    /// Only actual local text: stronger hierarchy using the existing
    /// embedded Fira Sans Bold for action labels, regular Fira Sans for
    /// prose, and Fira Mono Medium for page captions/technical values.
    /// No new font dependency/registry, fake glyphs, or global theme change.
    fn apply_text_style(world: &mut World, entity: Entity) {
        let role = world.get::<TypeRole>(entity).copied();
        let caption = world.get::<theme::ButtonCaption>(entity).is_some();
        if let Some(mut color) = world.get_mut::<TextColor>(entity) {
            // Keep semantic rust/teal states, but do not mute ordinary page
            // copy or actual controls: the ink on warm paper should read
            // cleanly, rather than a grey technical-console remnant.
            color.0 = if color.0 == theme::DANGER || color.0 == theme::WARM {
                RUST
            } else if color.0 == palette::ACCENT_TEAL {
                SECONDARY
            } else {
                INK
            };
        }
        let setting_title = world.get::<SettingTitle>(entity).is_some();
        let size = match (role, caption) {
            (Some(TypeRole::Display), _) => 42.,
            (Some(TypeRole::Heading), _) if setting_title => 18.,
            (Some(TypeRole::Heading), _) => 24.,
            (Some(TypeRole::Body), _) => 18.,
            (Some(TypeRole::Caption), _) => 16.,
            (Some(TypeRole::Metric), _) => 17.,
            (Some(TypeRole::Overline), true) => 18.,
            (Some(TypeRole::Overline), false) => 15.,
            (None, _) => return,
        };
        if let Some(mut font) = world.get_mut::<TextFont>(entity) {
            font.font_size = TextFont::from_font_size(size).font_size;
        }
        if caption && role == Some(TypeRole::Body) {
            // TypeRole is solely the shared ThemePlugin's visual-font
            // selection. The new entity still has Added<TypeRole> when
            // that plugin runs on PostUpdate. Reuse its existing Bold
            // handle, without duplicate loaded fonts or a new type system.
            world.entity_mut(entity).insert(TypeRole::Heading);
        }
    }

    fn icon(action: MenuAction) -> Option<Picture> {
        match action {
            MenuAction::OpenSolo | MenuAction::Solo | MenuAction::LoadSolo => Some(Picture::Solo),
            MenuAction::OpenCoop | MenuAction::OpenHost
            | MenuAction::OpenJoin
            | MenuAction::Host
            | MenuAction::LoadHost
            | MenuAction::Join => Some(Picture::Duo),
            MenuAction::Options => Some(Picture::Settings),
            MenuAction::Back => Some(Picture::Back),
            _ => None,
        }
    }
    fn add_ring(world: &mut World, art: &Art, target: Entity, picture: Picture) {
        world.spawn((
            Name::new(if picture == Picture::Error {
                "Feldbuch · Fehlermarkierung"
            } else {
                "Feldbuch · Fokus"
            }),
            ChildOf(target),
            Ring { target, picture },
            art.image(picture),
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
    }

    // One pass over ONLY a newly rebuilt session book, after Commands from
    // rebuild are applied and before native restore_focus/validation. Retain
    // the original entities/relations and change only their appearance.
    // Other pages (options, confirmation, report), shop, map and HUD never
    // receive these markers. No global ThemePlugin changes or race with its
    // painter: the locally skinned buttons/fields no longer have its markers.
    pub(super) fn decorate_new_books(world: &mut World) {
        let books: Vec<_> = world
            .query_filtered::<Entity, (With<Book>, Without<ImageNode>)>()
            .iter(world)
            .collect();
        if books.is_empty() {
            return;
        }
        let art = world.resource::<Art>().clone();
        for book in books {
            let frame = art.image(Picture::Book);
            let frame = if world.get::<SettingsBook>(book).is_some() || world.get::<ResearchBook>(book).is_some() || world.get::<CreateBook>(book).is_some() {
                // Expand only the plain paper; keep cloth spine/rings,
                // cover corners, edge tabs and the illustrated bottom
                // corner from the exact 600x704 original master.
                frame.with_mode(NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect {
                        min_inset: Vec2::new(95., 82.),
                        max_inset: Vec2::new(170., 100.),
                    },
                    ..default()
                }))
            } else {
                frame
            };
            world.entity_mut(book).insert(frame);
            let mut queue: Vec<_> = world
                .get::<Children>(book)
                .into_iter()
                .flat_map(|children| children.iter())
                .collect();
            while let Some(entity) = queue.pop() {
                if let Some(children) = world.get::<Children>(entity) {
                    queue.extend(children.iter());
                }
                if let Some(illustration) = world.get::<Illustration>(entity).copied() {
                    world.entity_mut(entity).insert(art.image(illustration.0));
                    continue;
                }
                if let Some(style) = world.get::<theme::StyledButton>(entity).copied() {
                    let picture = button_picture(
                        style.0,
                        false,
                        false,
                        world.get::<InteractionDisabled>(entity).is_some(),
                    );
                    let glyph = world.get::<MenuAction>(entity).copied().and_then(icon);
                    world
                        .entity_mut(entity)
                        .remove::<theme::StyledButton>()
                        .insert((
                            ButtonSkin(style.0),
                            art.image(picture),
                            Outline::new(px(2.), px(1.), Color::NONE),
                            BackgroundColor(button_fill(picture)),
                            BorderColor::all(Color::NONE),
                        ));
                    if let Some(mut node) = world.get_mut::<Node>(entity) {
                        node.min_height = px(48.);
                        node.border = UiRect::all(px(1.));
                        node.padding = UiRect::axes(px(16.), px(9.));
                        node.column_gap = px(6.);
                        node.border_radius = BorderRadius::px(4., 4., 4., 4.);
                    }
                    if world.get::<SettingsJumpTab>(entity).is_some(){
                        if let Some(mut node)=world.get_mut::<Node>(entity){
                            node.min_height=px(37.);
                            node.padding=UiRect::axes(px(10.),px(5.));
                            node.flex_shrink=0.;
                        }
                    }
                    if let Some(picture) = glyph {
                        let glyph = world
                            .spawn((
                                art.image(picture),
                                Pickable::IGNORE,
                                Node {
                                    width: px(20.),
                                    height: px(20.),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                            ))
                            .id();
                        world.entity_mut(entity).insert_child(0, glyph);
                    }
                    add_ring(world, &art, entity, Picture::Focus);
                    continue;
                }
                if let Some(style) = world.get::<StyledField>(entity).copied() {
                    world.entity_mut(entity).remove::<StyledField>().insert((
                        FieldSkin {
                            invalid: style.invalid,
                        },
                        BackgroundColor(MINT),
                        BorderColor::all(SECONDARY),
                        Outline::new(px(2.), px(1.), Color::NONE),
                        TextColor(INK),
                        TextCursorStyle {
                            color: INK,
                            selection_color: APRICOT,
                            unfocused_selection_color: MINT,
                            selected_text_color: Some(INK),
                            ..default()
                        },
                    ));
                    add_ring(world, &art, entity, Picture::Focus);
                    add_ring(world, &art, entity, Picture::Error);
                    continue;
                }
                apply_text_style(world, entity);
                // Restyle the existing status/section cards and header marks,
                // never arbitrary image/material colors.
                if let Some(mut fill) = world.get_mut::<BackgroundColor>(entity) {
                    if fill.0 == theme::CARD || fill.0 == theme::SURFACE {
                        fill.0 = MINT;
                    } else if fill.0 == Color::srgb(0.20, 0.10, 0.11) {
                        fill.0 = ERROR_PAPER;
                    } else if fill.0 == theme::WARM {
                        fill.0 = APRICOT;
                    } else if fill.0 == theme::ICE {
                        fill.0 = SECONDARY;
                    }
                }
                if let Some(mut border) = world.get_mut::<BorderColor>(entity) {
                    let map = |color| {
                        if color == Color::NONE {
                            color
                        } else {
                            ink_for(color)
                        }
                    };
                    border.top = map(border.top);
                    border.right = map(border.right);
                    border.bottom = map(border.bottom);
                    border.left = map(border.left);
                }
            }
        }
    }

    // FocusChangeEvents is a member of UiSystems::PostLayout in the actual
    // Bevy UI plugin. Ordering paint after it AND before Prepare creates a
    // transitive cycle. Paint only visual components after focus has resolved;
    // the already built UI layout and native actions are unchanged.
    pub(super) fn register_painters(app: &mut App) {
        app.add_systems(
            PostUpdate,
            (paint_books, paint_buttons, paint_fields, paint_rings)
                .chain()
                .after(bevy::input_focus::InputFocusSystems::FocusChangeEvents),
        );
    }

    pub(super) fn paint_books(
        art: Res<Art>,
        server: Option<Res<AssetServer>>,
        mut books: Query<&mut BackgroundColor, With<Book>>,
    ) {
        let fill = if art.ready(server.as_deref(), Picture::Book) {
            Color::NONE
        } else {
            PAPER
        };
        for mut background in &mut books {
            background.set_if_neq(BackgroundColor(fill));
        }
    }
    fn button_picture(style: ButtonStyle, hover: bool, press: bool, disabled: bool) -> Picture {
        // Disabled beats every other state. Native InteractionDisabled still
        // governs input and Tab; this is purely its image/ink.
        if disabled {
            Picture::Disabled
        } else if press {
            Picture::Down
        } else if hover {
            Picture::Hot
        } else if matches!(style, ButtonStyle::Primary | ButtonStyle::Selected) {
            Picture::Primary
        } else {
            Picture::Rest
        }
    }
    fn button_fill(picture: Picture) -> Color {
        match picture {
            Picture::Disabled => DISABLED,
            Picture::Primary => APRICOT,
            Picture::Down => Color::srgb_u8(234, 165, 106),
            Picture::Hot => Color::srgb_u8(186, 223, 204),
            _ => MINT,
        }
    }
    pub(super) fn paint_buttons(
        art: Res<Art>,
        server: Option<Res<AssetServer>>,
        focus: Res<InputFocus>,
        mut buttons: Query<(
            Entity,
            &ButtonSkin,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut ImageNode,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Outline,
            &Children,
        )>,
        mut captions: Query<&mut TextColor, With<theme::ButtonCaption>>,
        production_selection:Option<Res<ProductionSelection>>,
        production_buttons:Query<&production::Select>,
        menu_state:Option<Res<MenuState>>,
        settings_tabs:Query<&SettingsJumpTab>,
        mut settings_dots:Query<(&SettingsSelectedDot,&mut Visibility)>,
    ) {
        let selected=production_selection.as_deref().map_or(Scope::Team,|p|p.0);
        let category=menu_state.as_deref().map_or(options::Category::Graphics,|s|s.settings_category);
        for (dot,mut visibility) in &mut settings_dots{
            visibility.set_if_neq(if dot.0==category{Visibility::Inherited}else{Visibility::Hidden});
        }
        let ring_available = art.ready(server.as_deref(), Picture::Focus);
        for (
            entity,
            style,
            hover,
            press,
            disabled,
            mut image,
            mut fill,
            mut border,
            mut outline,
            children,
        ) in &mut buttons
        {
            let scope_style=production_buttons.get(entity).ok().map_or(style.0,|pick|
                if pick.0==selected{ButtonStyle::Selected}else{ButtonStyle::Quiet});
            let effective_style=settings_tabs.get(entity).ok().map_or(scope_style,|tab|
                if tab.0==category{ButtonStyle::Selected}else{ButtonStyle::Quiet});
            let picture = button_picture(effective_style, hover.get(), press, disabled);
            let image_ready = art.ready(server.as_deref(), picture);
            let handle = art.handle(picture);
            if image.image != handle {
                image.image = handle;
            }
            fill.set_if_neq(BackgroundColor(if image_ready {
                Color::NONE
            } else {
                button_fill(picture)
            }));
            border.set_if_neq(BorderColor::all(if image_ready {
                Color::NONE
            } else {
                SECONDARY
            }));
            outline.set_if_neq(Outline::new(
                px(2.),
                px(1.),
                if focus.get() == Some(entity) && !ring_available {
                    INK
                } else {
                    Color::NONE
                },
            ));
            let ink = if disabled {
                DISABLED_INK
            } else if style.0 == ButtonStyle::Danger {
                RUST
            } else {
                INK
            };
            for child in children.iter() {
                if let Ok(mut color) = captions.get_mut(child) {
                    color.set_if_neq(TextColor(ink));
                }
            }
        }
    }
    pub(super) fn paint_fields(
        art: Res<Art>,
        server: Option<Res<AssetServer>>,
        focus: Res<InputFocus>,
        mut fields: Query<(
            Entity,
            &FieldSkin,
            &Hovered,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Outline,
        )>,
    ) {
        let ring_available = art.ready(server.as_deref(), Picture::Focus);
        for (entity, field, hovered, mut fill, mut border, mut outline) in &mut fields {
            let focused = focus.get() == Some(entity);
            fill.set_if_neq(BackgroundColor(if field.invalid {
                ERROR_PAPER
            } else {
                MINT
            }));
            border.set_if_neq(BorderColor::all(if field.invalid {
                RUST
            } else if focused || hovered.get() {
                INK
            } else {
                SECONDARY
            }));
            outline.set_if_neq(Outline::new(
                px(2.),
                px(1.),
                if focused && !ring_available {
                    INK
                } else {
                    Color::NONE
                },
            ));
        }
    }
    pub(super) fn paint_rings(
        focus: Res<InputFocus>,
        art: Res<Art>,
        server: Option<Res<AssetServer>>,
        fields: Query<&FieldSkin>,
        mut rings: Query<(&Ring, &mut Visibility)>,
    ) {
        for (ring, mut visibility) in &mut rings {
            let shown = match ring.picture {
                Picture::Focus => focus.get() == Some(ring.target),
                Picture::Error => fields.get(ring.target).is_ok_and(|f| f.invalid),
                _ => false,
            };
            visibility.set_if_neq(if shown && art.ready(server.as_deref(), ring.picture) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use bevy::ecs::system::RunSystemOnce;

        fn production_book_fixture() -> App { book_fixture(false) }
        fn book_fixture(live_stats:bool) -> App {book_fixture_with_controller(live_stats,false)}
        fn book_fixture_with_controller(live_stats:bool,controller:bool) -> App {
            // Actual production rebuild/observer, validators, queue, and
            // paint systems, with no AssetServer/renderer/network or disk.
            // Art falls back to local colors in this CPU world.
            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<GameState>()
                .insert_resource(InputMode::Menu)
                .insert_resource(Role::Solo)
                .insert_resource(NetStatus::Offline)
                .init_resource::<HostInfo>()
                .init_resource::<HostTunnel>()
                .init_resource::<MenuState>()
                .init_resource::<Inputs>()
                .init_resource::<NetRequests>()
                .init_resource::<SaveNotice>()
                .init_resource::<Preferences>()
                .init_resource::<InputFocus>()
                .init_resource::<UiSignals>()
                .init_resource::<Art>()
                .add_message::<AppExit>()
                .init_resource::<ButtonInput<KeyCode>>()
                .add_message::<crate::economy::research::ResearchPurchaseIntent>()
                .add_plugins((production::ProductionUiPlugin,research::ResearchUiPlugin))
                .add_observer(on_activate)
                .add_systems(First,remember_mode)
                .add_systems(
                    Update,
                    (
                        toggle_pause,
                        read_fields,
                        controller_menu,
                        receive_binding_capture,
                        run_commands,
                        publish_binding_capture,
                        refresh_research_view,
                        rebuild,
                        research::refresh_wallet,
                        production::refresh_page,
                        decorate_new_books,
                        restore_focus,
                        update_availability,
                    )
                        .chain(),
                )
                // Match the Bevy UI/focus set ordering from the native app.
                .configure_sets(
                    PostUpdate,
                    (bevy::ui::UiSystems::Prepare, bevy::ui::UiSystems::PostLayout).chain(),
                )
                .configure_sets(
                    PostUpdate,
                    bevy::input_focus::InputFocusSystems::FocusChangeEvents
                        .in_set(bevy::ui::UiSystems::PostLayout),
                )
                .add_systems(
                    PostUpdate,
                    (|| {}).in_set(bevy::input_focus::InputFocusSystems::FocusChangeEvents),
                );
            if live_stats{
                app.add_plugins((crate::planet::ice::IcePlugin,crate::economy::ledger::LedgerPlugin,crate::stats::ProductionStatsPlugin))
                    .configure_sets(FixedUpdate,(SimSet::Tools,SimSet::Thaw,SimSet::Ledger,SimSet::AfterThaw,SimSet::Output).chain())
                    .init_resource::<crate::session::SnapshotEpoch>()
                    .init_resource::<crate::session::TickHits>()
                    .init_resource::<crate::session::TickThaw>()
                    .init_resource::<crate::session::TickVolume>();
                let mut values=Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
                values.welt.radius_m=4.;values.welt.hex_ziel_m2=12.;
                let grid=crate::planet::grid::PlanetGrid::new(4.,12.);
                let ice=crate::planet::ice::IceWorld::new(&grid,values.welt.abschluss_prozent);
                let mut players=crate::session::Players::default();
                let center=grid.center(crate::session::types::HexId(0));
                players.join(PlayerId::HOST,crate::session::types::PlayerPose{pos:center*4.,look:center.any_orthonormal_vector()});
                app.insert_resource(values).insert_resource(grid).insert_resource(ice).insert_resource(players);
            }
            if controller{
                app.add_plugins((bevy::input::InputPlugin,crate::input::gamepad::ControllerInputPlugin));
                app.world_mut().spawn((Window{focused:true,..default()},PrimaryWindow));
            }
            register_painters(&mut app);
            app.world_mut().resource_mut::<MenuState>().save_preview =
                Some("Isolierter Prüfeintrag".into());
            app.update();
            app
        }
        fn key(app: &mut App, name: String) -> Option<Entity> {
            let world = app.world_mut();
            world
                .query::<(Entity, &WidgetKey)>()
                .iter(world)
                .find_map(|(entity, widget)| (widget.0 == name).then_some(entity))
        }
        fn action(app: &mut App, name: MenuAction) -> Entity {
            key(app, action_key(name)).expect("actual menu action")
        }
        fn edit(app: &mut App, field: Field, value: &str) -> Entity {
            let entity = key(app, field_key(field)).expect("actual text field");
            app.world_mut()
                .entity_mut(entity)
                .insert(EditableText::new(value));
            entity
        }
        fn activate(app: &mut App, name: MenuAction) {
            let entity = action(app, name);
            app.world_mut().trigger(Activate { entity });
            app.update();
        }
        #[test]
        fn e237_native_world_list_create_seed_and_single_back_edge(){
            let mut app=production_book_fixture();
            assert!(has_action(&mut app,MenuAction::OpenSolo));
            assert!(!has_action(&mut app,MenuAction::LoadSolo));
            activate(&mut app,MenuAction::OpenSolo);
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::Solo);
            assert_eq!(count::<WorldListFooter>(&mut app),1);
            let selected=action(&mut app,MenuAction::SelectWorld(WorldChoice::Legacy));
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(selected));
            assert!(has_action(&mut app,MenuAction::LoadSolo));
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            activate(&mut app,MenuAction::OpenCreate);
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::CreateSolo);
            assert!(!has_action(&mut app,MenuAction::LoadSolo));
            edit(&mut app,Field::Seed,"18446744073709551616");app.update();
            let create=action(&mut app,MenuAction::Solo);
            assert!(app.world().get::<InteractionDisabled>(create).is_some());
            edit(&mut app,Field::Seed,"42");app.update();
            assert_eq!(app.world().resource::<Inputs>().seed(),Ok(Some(42)));
            assert!(app.world().get::<InteractionDisabled>(create).is_none());
            let back=action(&mut app,MenuAction::Back);
            app.world_mut().trigger(Activate{entity:back});
            app.world_mut().trigger(Activate{entity:back});
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            app.update();
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::Solo);
            assert_eq!(count::<WorldListFooter>(&mut app),1);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::Home);
            let solo=action(&mut app,MenuAction::OpenSolo);
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(solo));
        }
        #[test]
        fn e237_world_title_modal_does_not_dispatch_load_or_change_slot_identity(){
            use crate::{save::ModeSlot,session::mode::{WorldMode,WorldId}};
            let mut app=production_book_fixture();
            let slot=ModeSlot{mode:WorldMode::Campaign,id:WorldId::checked([9;16]).unwrap(),campaign_container:true};
            app.world_mut().resource_mut::<MenuState>().mode_slots=vec![WorldEntry{slot,modified:None,available:true}];
            activate(&mut app,MenuAction::OpenSolo);
            assert!(has_action(&mut app,MenuAction::RenameWorld(slot)));
            activate(&mut app,MenuAction::RenameWorld(slot));
            let field=key(&mut app,field_key(Field::WorldTitle)).unwrap();
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(field));
            assert!(!has_action(&mut app,MenuAction::LoadModeSolo(slot)));
            let _=edit(&mut app,Field::WorldTitle,"Untested local name");
            app.update();
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            activate(&mut app,MenuAction::Back);
            assert!(has_action(&mut app,MenuAction::LoadModeSolo(slot)));
            assert_eq!(app.world().resource::<MenuState>().selected_world,Some(WorldChoice::Explicit(slot)));
            assert!(app.world().resource::<MenuState>().world_titles.raw(slot).is_none());
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            assert_eq!(split_paste(Field::WorldTitle,"Northern Station"),("Northern Station".into(),None));
        }
        #[test]
        fn e237_world_selection_dispatches_only_the_selected_mode_slot(){
            use crate::{save::ModeSlot,session::mode::{WorldMode,WorldId}};
            let mut app=production_book_fixture();
            let a=ModeSlot{mode:WorldMode::Campaign,id:WorldId::checked([1;16]).unwrap(),campaign_container:true};
            let b=ModeSlot{mode:WorldMode::Freeplay,id:WorldId::checked([2;16]).unwrap(),campaign_container:false};
            let bad=ModeSlot{mode:WorldMode::Freeplay,id:WorldId::checked([3;16]).unwrap(),campaign_container:false};
            app.world_mut().resource_mut::<MenuState>().mode_slots=vec![WorldEntry{slot:a,modified:None,available:true},WorldEntry{slot:b,modified:None,available:true},WorldEntry{slot:bad,modified:None,available:false}];
            activate(&mut app,MenuAction::OpenSolo);
            assert!(has_action(&mut app,MenuAction::LoadModeSolo(a)));
            assert!(!has_action(&mut app,MenuAction::SelectWorld(WorldChoice::Explicit(bad))));
            let stale=app.world_mut().spawn(MenuAction::LoadModeSolo(b)).id();
            app.world_mut().trigger(Activate{entity:stale});app.world_mut().despawn(stale);app.update();
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            activate(&mut app,MenuAction::SelectWorld(WorldChoice::Explicit(b)));
            assert!(!has_action(&mut app,MenuAction::LoadModeSolo(a)));
            assert!(has_action(&mut app,MenuAction::LoadModeSolo(b)));
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            let path=b.path(crate::test_world::active()).unwrap();
            activate(&mut app,MenuAction::LoadModeSolo(b));
            assert_eq!(app.world().resource::<NetRequests>().0,[NetRequest::Load{path:Some(path),port:None}]);
        }
        #[test]
        fn e156_e158_native_menu_excludes_old_actions_while_freeplay_owns_focus(){
            let mut app=production_book_fixture();
            app.init_resource::<FreeplayEditor>();
            app.update();
            activate(&mut app,MenuAction::OpenSolo);
            activate(&mut app,MenuAction::OpenCreate);
            let campaign=action(&mut app,MenuAction::CampaignSolo);
            assert!(app.world().get::<Button>(campaign).is_some());
            activate(&mut app,MenuAction::FreeplaySolo);
            assert!(app.world().resource::<FreeplayEditor>().is_open());
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::WorldEditor);
            assert_eq!(count::<MenuRoot>(&mut app),0);
            assert!(!allowed_page_action(Modal::WorldEditor,HomePage::Home,GameState::Menu,MenuAction::CampaignSolo));
            assert!(!allowed_page_action(Modal::WorldEditor,HomePage::Home,GameState::Menu,MenuAction::Host));
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            app.world_mut().resource_mut::<FreeplayEditor>().cancel();
            app.world_mut().run_system_once(sync_mode_editor).unwrap();
            app.update();
            assert!(!app.world().resource::<FreeplayEditor>().is_open());
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
            assert_eq!(count::<MenuRoot>(&mut app),1);
        }
        fn count<T: Component>(app: &mut App) -> usize {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<T>>()
                .iter(world)
                .count()
        }
        fn has_action(app: &mut App, name: MenuAction) -> bool {
            key(app, action_key(name)).is_some()
        }



        #[test]
        fn e128_live_research_actual_intent_host_receipt_and_modal_focus(){
            use crate::{
                balancing::campaign::CampaignSettings,
                economy::{ledger::Ledger,research::{ResearchState,ResearchTrack,ResearchNode,ResearchPurchaseOutcomes,ResearchFeedback}},
                session::{Outbox,Inbox,ToHost,NextSeq,TickActions,SnapshotEpoch,LocalPlayer,begin_tick},
            };
            let mut app=book_fixture(true);
            app.world_mut().insert_resource(State::new(GameState::Playing));
            app.world_mut().insert_resource(Role::Host);
            app.update();
            assert!(!has_action(&mut app,MenuAction::Research),"no research in legacy round");
            let cfg=CampaignSettings::parse_fragment(include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")).unwrap();
            app.insert_resource(FrozenCampaignProfile::freeze(cfg.clone()).unwrap())
                .insert_resource(ResearchState::from_frozen(&cfg).unwrap())
                .insert_resource(LocalPlayer(PlayerId::HOST))
                .init_resource::<ResearchPurchaseOutcomes>()
                .init_resource::<ResearchFeedback>()
                .init_resource::<Outbox>().init_resource::<Inbox>().init_resource::<ToHost>()
                .init_resource::<NextSeq>().init_resource::<TickActions>();
            {
                let w=app.world_mut();
                let mut values=w.resource_mut::<Balancing>();
                let breath=values.werkzeuge["atem"].preis;
                values.wirtschaft.startgeld=1000.+breath;
            }
            app.world_mut().run_schedule(crate::session::RoundSetup);
            app.update();
            assert!(has_action(&mut app,MenuAction::Research));
            activate(&mut app,MenuAction::Research);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::Research);
            assert_eq!(count::<ResearchBook>(&mut app),1);
            let target=ResearchNode::new(ResearchTrack::Thermodynamics,1);
            let locked=ResearchNode::new(ResearchTrack::Plasma,1);
            let price=app.world().resource::<ResearchState>().quote(app.world().resource::<Ledger>(),target).price.unwrap();
            let start=app.world().resource::<Ledger>().money;
            let find=|w:&mut World,target|w.query::<(Entity,&research::ResearchBuy)>().iter(w)
                .find_map(|(e,n)|(n.0==target).then_some(e)).unwrap();
            assert_eq!(count::<research::ResearchBuy>(&mut app),15);
            let locked_e=find(app.world_mut(),locked);
            assert!(app.world().get::<InteractionDisabled>(locked_e).is_some());
            assert!(app.world().get::<TabIndex>(locked_e).is_none());
            let e=find(app.world_mut(),target);
            assert!(app.world().get::<TabIndex>(e).is_some());
            app.world_mut().resource_mut::<InputFocus>().set(e,FocusCause::Navigated);
            app.world_mut().trigger(Activate{entity:e});
            app.world_mut().trigger(Activate{entity:e});
            app.update();
            assert_eq!(app.world().resource::<Ledger>().money,start);
            assert_eq!(app.world().resource::<ResearchState>().rank(target.track),0);
            let epoch=app.world().resource::<SnapshotEpoch>().0;
            let pending=app.world().resource::<research::ResearchPending>().waiting(epoch).unwrap();
            assert_eq!(pending.target,target);
            // Real local E128 intent reader -> normal authenticated action
            // numbering -> real E128 authority consumer -> correlated outcome.
            app.world_mut().run_system_once(crate::economy::research::local_ui).unwrap();
            app.world_mut().run_system_once(begin_tick).unwrap();
            app.world_mut().run_system_once(crate::economy::research::apply_actions).unwrap();
            app.world_mut().run_system_once(crate::economy::research::local_ui).unwrap();
            assert!(app.world().resource::<ResearchPurchaseOutcomes>().get(pending.token,epoch).is_some());
            app.update();
            assert!(app.world().resource::<research::ResearchPending>().waiting(epoch).is_none());
            assert_eq!(app.world().resource::<ResearchState>().rank(target.track),1);
            assert_eq!(app.world().resource::<Ledger>().money,start-price);
            {
                let w=app.world_mut();
                assert!(w.query::<&Text>().iter(w).any(|t|t.0.contains("Bestätigt")));
            }
            let owned=find(app.world_mut(),target);
            assert!(app.world().get::<InteractionDisabled>(owned).is_some());
            // Only a wallet number changes: existing button entity, book and
            // focus remain the same. No extra purchase or root remount.
            let next=find(app.world_mut(),ResearchNode::new(ResearchTrack::Geology,1));
            app.world_mut().resource_mut::<InputFocus>().set(next,FocusCause::Navigated);
            app.world_mut().resource_mut::<Ledger>().money+=0.01;
            app.update();
            assert!(app.world().get_entity(next).is_ok());
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(next));
            app.world_mut().resource_mut::<Preferences>().language=crate::preferences::LocalLanguage::En;
            app.update();
            {
                let w=app.world_mut();
                assert!(w.query::<&Text>().iter(w).any(|t|t.0=="Research journal"));
                assert!(w.query::<&Text>().iter(w).any(|t|t.0.contains("Confirmed")));
            }
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
            let back=action(&mut app,MenuAction::Research);
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(back));
            activate(&mut app,MenuAction::Research);
            app.world_mut().remove_resource::<FrozenCampaignProfile>();
            app.update();
            assert_eq!(app.world().resource::<MenuState>().modal, Modal::None);
            assert!(!has_action(&mut app, MenuAction::Research));
        }

        #[test]
        fn e121_toggle_off_in_settings_keeps_controller_cancel_reachable() {
            use crate::input::gamepad::PadControl;
            use bevy::input::gamepad::{
                GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent,
                RawGamepadEvent,
            };
            let mut app = book_fixture_with_controller(false, true);
            let id = app.world_mut().spawn_empty().id();
            app.world_mut().write_message(GamepadConnectionEvent::new(
                id,
                GamepadConnection::Connected {
                    name: "controller settings fixture".into(),
                    vendor_id: None,
                    product_id: None,
                },
            ));
            app.update();
            app.update();
            activate(&mut app, MenuAction::Options);
            activate(&mut app, MenuAction::Change(Setting::Gamepad, 1));
            assert!(!app.world().resource::<Preferences>().gamepad);
            assert!(app.world().resource::<ControllerSettingsOpen>().0);
            app.update();
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(id, PadControl::East.button(), 1.),
            ));
            app.update();
            assert_eq!(app.world().resource::<MenuState>().modal, Modal::None);
            assert!(app.world().resource::<Preferences>().gamepad);
            assert!(!app.world().resource::<ControllerSettingsOpen>().0);
        }

        #[test]
        fn e121_native_rebinding_capture_replug_conflict_swap_cancel_and_profile_reload() {
            use crate::input::gamepad::PadControl;
            use crate::preferences::LocalLanguage;
            use bevy::input::gamepad::{
                GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent,
                RawGamepadEvent,
            };
            let mut app = book_fixture_with_controller(false, true);
            let connect = |a: &mut App| {
                let id = a.world_mut().spawn_empty().id();
                a.world_mut().write_message(GamepadConnectionEvent::new(
                    id,
                    GamepadConnection::Connected {
                        name: "native binding fixture".into(),
                        vendor_id: None,
                        product_id: None,
                    },
                ));
                a.update();
                a.update();
                id
            };
            let press = |a: &mut App, id: Entity, p: PadControl, v: f32| {
                a.world_mut().write_message(RawGamepadEvent::Button(
                    RawGamepadButtonChangedEvent::new(id, p.button(), v),
                ));
                a.update();
            };
            // Headless fixture has no visibility/layout propagation. Mark only
            // the actual focused native button visible; activation still goes
            // through the real Bevy input sampler and MenuAction observer.
            let focus_action = |a: &mut App, name: MenuAction| {
                let e = action(a, name);
                a.world_mut()
                    .entity_mut(e)
                    .insert(InheritedVisibility::VISIBLE);
                a.world_mut()
                    .resource_mut::<InputFocus>()
                    .set(e, FocusCause::Navigated);
            };
            let first = connect(&mut app);
            let original = app.world().resource::<Preferences>().clone();
            activate(&mut app, MenuAction::Options);
            activate(&mut app, MenuAction::Bindings);
            assert!(matches!(
                app.world().resource::<MenuState>().binding_page,
                Some(BindingPage::List)
            ));
            let capture = MenuAction::BindCapture(ControlAction::UiPrevious, Alternative::Primary);
            focus_action(&mut app, capture);
            press(&mut app, first, PadControl::South, 1.);
            assert!(matches!(
                app.world().resource::<MenuState>().binding_page,
                Some(BindingPage::Listening(..))
            ));
            assert!(app.world().resource::<ControllerCapture>().0);
            app.update();
            assert!(
                app.world()
                    .resource::<ControllerFrame>()
                    .candidate
                    .is_none(),
                "held activation cannot bind itself"
            );
            let second = connect(&mut app);
            press(&mut app, second, PadControl::Down, 1.);
            assert_eq!(
                app.world().resource::<ControllerFrame>().device,
                Some(first)
            );
            app.world_mut().write_message(GamepadConnectionEvent::new(
                first,
                GamepadConnection::Disconnected,
            ));
            app.update();
            app.update();
            assert_eq!(
                app.world().resource::<ControllerFrame>().device,
                Some(second)
            );
            assert!(!app.world().resource::<ControllerFrame>().armed);
            assert!(matches!(
                app.world().resource::<MenuState>().binding_page,
                Some(BindingPage::Listening(..))
            ));
            press(&mut app, second, PadControl::Down, 0.);
            press(&mut app, second, PadControl::Down, 1.);
            let state = app.world().resource::<MenuState>();
            let Some(BindingPage::Confirm(offer)) = state.binding_page.as_ref() else {
                panic!("actual capture did not show offer")
            };
            assert_eq!(
                offer.conflicts,
                vec![(ControlAction::UiNext, Alternative::Primary)]
            );
            assert!(offer.proposal.is_some());
            assert!(!app.world().resource::<ControllerCapture>().0);
            assert_eq!(state.controller_draft.as_ref(), Some(&original.controller));
            let w = app.world_mut();
            assert!(
                w.query::<&Text>()
                    .iter(w)
                    .any(|t| t.0.contains("TASTENKONFLIKT"))
            );
            assert_eq!(w.resource::<Preferences>().controller, original.controller);
            let confirm = action(&mut app, MenuAction::BindAccept);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(confirm));
            focus_action(&mut app, MenuAction::BindAccept);
            app.update(); // incoming held button cannot re-activate a new target
            press(&mut app, second, PadControl::Down, 0.);
            press(&mut app, second, PadControl::South, 1.);
            let state = app.world().resource::<MenuState>();
            assert!(matches!(state.binding_page, Some(BindingPage::List)));
            let draft = state.controller_draft.clone().unwrap();
            assert_eq!(
                draft.binding(ControlAction::UiPrevious)[0],
                Some(PadControl::Down)
            );
            assert_eq!(
                draft.binding(ControlAction::UiNext)[0],
                Some(PadControl::Up)
            );
            assert_eq!(draft.revision, original.controller.revision + 1);
            assert_eq!(
                app.world().resource::<Preferences>().controller,
                original.controller
            );
            assert_eq!(
                app.world().resource::<GamepadConfig>().clone(),
                original.controller
            );
            press(&mut app, second, PadControl::South, 0.);
            // Interact overlaps both Jump and VehicleWork; South cannot safely swap.
            activate(
                &mut app,
                MenuAction::BindCapture(ControlAction::Interact, Alternative::Primary),
            );
            app.update();
            press(&mut app, second, PadControl::South, 1.);
            let state = app.world().resource::<MenuState>();
            let Some(BindingPage::Confirm(offer)) = state.binding_page.as_ref() else {
                panic!("missing conflict")
            };
            assert!(offer.conflicts.len() > 1 && offer.proposal.is_none());
            assert!(!has_action(&mut app, MenuAction::BindAccept));
            press(&mut app, second, PadControl::South, 0.);
            press(&mut app, second, PadControl::East, 1.);
            assert!(matches!(
                app.world().resource::<MenuState>().binding_page,
                Some(BindingPage::List)
            ));
            press(&mut app, second, PadControl::East, 0.);
            assert_eq!(
                app.world()
                    .resource::<MenuState>()
                    .controller_draft
                    .as_ref(),
                Some(&draft)
            );
            // English, native alternate capture; clear it again via existing menu action.
            app.world_mut().resource_mut::<Preferences>().language = LocalLanguage::En;
            app.update();
            activate(
                &mut app,
                MenuAction::BindCapture(ControlAction::JumpJetpack, Alternative::Secondary),
            );
            app.update();
            press(&mut app, second, PadControl::North, 1.);
            let w = app.world_mut();
            assert!(
                w.query::<&Text>()
                    .iter(w)
                    .any(|t| t.0.contains("NO CONFLICT"))
            );
            press(&mut app, second, PadControl::North, 0.);
            activate(&mut app, MenuAction::BindAccept);
            assert_eq!(
                app.world()
                    .resource::<MenuState>()
                    .controller_draft
                    .as_ref()
                    .unwrap()
                    .binding(ControlAction::JumpJetpack)[1],
                Some(PadControl::North)
            );
            activate(
                &mut app,
                MenuAction::BindClear(ControlAction::JumpJetpack, Alternative::Secondary),
            );
            assert_eq!(
                app.world()
                    .resource::<MenuState>()
                    .controller_draft
                    .as_ref()
                    .unwrap()
                    .binding(ControlAction::JumpJetpack)[1],
                None
            );
            activate(&mut app, MenuAction::Back); // editor returns to the real Settings
            let candidate = settings_candidate(
                app.world().resource::<MenuState>(),
                app.world().resource::<Preferences>(),
            );
            // Real atomic Preferences writer + normal loader, but an explicitly
            // isolated temp profile instead of the user's current settings.
            let restarted = candidate.isolated_roundtrip().unwrap();
            assert_eq!(restarted, candidate);
            assert_eq!(
                restarted.controller.binding(ControlAction::UiPrevious)[0],
                Some(PadControl::Down)
            );
            // Cancel entire transaction: release focus, keep active map intact.
            activate(&mut app, MenuAction::Back);
            assert_eq!(app.world().resource::<Preferences>().clone(), original);
            assert!(
                app.world()
                    .resource::<MenuState>()
                    .controller_draft
                    .is_none()
            );
            assert!(!app.world().resource::<ControllerCapture>().0);
        }

        #[test]
        fn e121_controller_menu_actual_pad_pause_value_scroll_back_and_paste(){
            use bevy::input::gamepad::{GamepadConnection,GamepadConnectionEvent,RawGamepadEvent,RawGamepadButtonChangedEvent};
            use crate::input::gamepad::PadControl;
            let mut app=book_fixture_with_controller(false,true);
            let id=app.world_mut().spawn_empty().id();
            app.world_mut().write_message(GamepadConnectionEvent::new(id,GamepadConnection::Connected{
                name:"menu-controller fixture".into(),vendor_id:None,product_id:None
            }));
            app.update();
            let press=|a:&mut App,p:PadControl,v:f32|{
                a.world_mut().write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(id,p.button(),v)));
                a.update();
            };
            app.world_mut().insert_resource(State::new(GameState::Playing));
            app.world_mut().insert_resource(InputMode::Play);
            app.update();app.update(); // actual context change + neutral
            press(&mut app,PadControl::Start,1.);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
            press(&mut app,PadControl::Start,0.);
            app.update();
            activate(&mut app,MenuAction::Options);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::Settings);
            let initial=app.world().resource::<Preferences>().master;
            let plus=action(&mut app,MenuAction::Change(Setting::Master,1));
            app.world_mut().resource_mut::<InputFocus>().set(plus,FocusCause::Navigated);
            press(&mut app,PadControl::Left,1.);
            let changed=app.world().resource::<Preferences>().master;
            let mut expected=app.world().resource::<MenuState>().options_before.clone().unwrap();
            Setting::Master.adjust(&mut expected,-1);
            assert_eq!(changed,expected.master,"one value edge");
            app.update();
            assert_eq!(app.world().resource::<Preferences>().master,changed,"held not repeated");
            press(&mut app,PadControl::Left,0.);
            let scroll={
                let w=app.world_mut();
                let e=w.query_filtered::<Entity,With<MenuScroll>>().single(w).unwrap();
                let mut node=w.get_mut::<ComputedNode>(e).unwrap();
                node.size=Vec2::new(320.,360.);node.content_size=Vec2::new(320.,1200.);node.inverse_scale_factor=1.;
                e
            };
            press(&mut app,PadControl::Rb,1.);
            assert!(app.world().get::<ScrollPosition>(scroll).unwrap().0.y>0.);
            press(&mut app,PadControl::Rb,0.);
            press(&mut app,PadControl::Lb,1.);
            assert_eq!(app.world().get::<ScrollPosition>(scroll).unwrap().0.y,0.);
            press(&mut app,PadControl::Lb,0.);
            press(&mut app,PadControl::East,1.);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
            assert_eq!(app.world().resource::<Preferences>().master,initial,"Back preserves original settings rollback");
            press(&mut app,PadControl::East,0.);
            press(&mut app,PadControl::East,1.);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
            press(&mut app,PadControl::East,0.);
            // Actual form field gains one TextEdit::Paste; test fixture does
            // not run clipboard paste helper, so no private clipboard read.
            app.world_mut().insert_resource(State::new(GameState::Menu));
            app.world_mut().insert_resource(InputMode::Menu);
            app.update();app.update();
            activate(&mut app,MenuAction::OpenCoop);
            activate(&mut app,MenuAction::OpenJoin);
            let addr=key(&mut app,field_key(Field::Address)).unwrap();
            app.world_mut().resource_mut::<InputFocus>().set(addr,FocusCause::Navigated);
            press(&mut app,PadControl::West,1.);
            assert!(app.world().get::<EditableText>(addr).unwrap().pending_edits.contains(&TextEdit::Paste));
        }

        #[test]
        fn e124_live_production_pause_navigation_focus_locale_and_epoch(){
            use crate::{
                preferences::LocalLanguage,
                session::{SnapshotEpoch,TickHits,types::{Cause,HexId,SurfaceHit,HitShape}},
                stats::production::ProductionStats,
            };
            let mut app=book_fixture(true);
            // Real same UI state path, with small historical area fixture and
            // actual IcePlugin/LedgerPlugin/StatsPlugin schedules.
            app.world_mut().insert_resource(State::new(GameState::Playing));
            app.world_mut().insert_resource(Role::Host);
            app.update();
            assert!(has_action(&mut app,MenuAction::Production));
            let center=app.world().resource::<crate::planet::grid::PlanetGrid>().center(HexId(0));
            app.world_mut().resource_mut::<TickHits>().0=vec![SurfaceHit{
                cause:Cause::Player(PlayerId::HOST),
                shape:HitShape::Disc{center,radius_m:0.11},
                max_area_m2:None,thermal:None,
            }];
            app.world_mut().run_schedule(FixedUpdate);
            assert!(app.world().resource::<ProductionStats>().team.amounts.direct>0.);
            let ledger=app.world().resource::<crate::economy::ledger::Ledger>().earned;
            assert!(ledger>0.);
            activate(&mut app,MenuAction::Production);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::Production);
            assert_eq!(count::<Book>(&mut app),1);
            assert_eq!(count::<MenuScroll>(&mut app),1);
            assert_eq!(count::<production::LiveBody>(&mut app),1);
            assert!(!has_action(&mut app,MenuAction::Resume));
            let body_root={
                let w=app.world_mut();
                w.query_filtered::<Entity,With<MenuRoot>>().single(w).unwrap()
            };
            let host_button={
                let w=app.world_mut();
                w.query::<(Entity,&production::Select)>().iter(w)
                    .find_map(|(e,c)|(c.0==Scope::Player(PlayerId::HOST)).then_some(e)).unwrap()
            };
            app.world_mut().resource_mut::<InputFocus>().set(host_button,FocusCause::Navigated);
            app.world_mut().trigger(Activate{entity:host_button});
            app.update();
            assert_eq!(app.world().resource::<ProductionSelection>().0,Scope::Player(PlayerId::HOST));
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(host_button));
            {
                let w=app.world_mut();
                let mut q=w.query::<&Text>();
                assert!(q.iter(w).any(|t|t.0=="Gemeinsames Konto"));
                assert!(q.iter(w).any(|t|t.0.contains("m²")));
            }
            // Real host state updates while paused: refresh report body on
            // a new second without remounting scope tabs or focus/scroll.
            let (body,old_child)={
                let w=app.world_mut();
                let (e,c)=w.query_filtered::<(Entity,&Children),With<production::LiveBody>>().single(w).unwrap();
                (e,c.iter().next().unwrap())
            };
            for _ in 0..30{app.world_mut().run_schedule(FixedUpdate);}
            app.world_mut().insert_resource(NetStatus::Connected);
            app.update();
            {
                let w=app.world_mut();
                assert_eq!(w.query_filtered::<Entity,With<MenuRoot>>().single(w).unwrap(),body_root);
                assert!(w.get_entity(host_button).is_ok());
                assert_eq!(w.resource::<InputFocus>().get(),Some(host_button));
                assert!(w.get::<Children>(body).unwrap().iter().all(|e|e!=old_child));
            }
            // Live locale change rebuilds only on actual language change and
            // restores logical scope focus (not an unrelated first action).
            app.world_mut().resource_mut::<Preferences>().language=LocalLanguage::En;
            app.update();
            {
                let w=app.world_mut();
                let mut q=w.query::<&Text>();
                assert!(q.iter(w).any(|t|t.0=="Station journal · production"));
                assert!(q.iter(w).any(|t|t.0=="Team account"));
                assert!(!q.iter(w).any(|t|t.0=="Gemeinsames Konto"));
            }
            let focused=app.world().resource::<InputFocus>().get().unwrap();
            assert_eq!(app.world().get::<production::Select>(focused).unwrap().0,Scope::Player(PlayerId::HOST));
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
            let restored=action(&mut app,MenuAction::Production);
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(restored));
            activate(&mut app,MenuAction::Production);
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
            assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu,"one Escape is Back, never Resume");
            // New local epoch before the first new tick, then guest snapshot:
            // previous Host numbers must not be presented as this new round.
            activate(&mut app,MenuAction::Production);
            app.world_mut().resource_mut::<SnapshotEpoch>().0+=1;
            app.update();
            {
                let w=app.world_mut();
                assert!(!w.query::<&Text>().iter(w).any(|t|t.0=="Team account"));
            }
            app.world_mut().insert_resource(Role::Guest);
            app.update();
            assert_eq!(count::<production::Select>(&mut app),0);
            assert_eq!(count::<production::LiveBody>(&mut app),1);
            {
                let w=app.world_mut();
                assert!(w.query::<&Text>().iter(w).any(|t|t.0.contains("Open production on the host")));
            }
            activate(&mut app,MenuAction::Back);
            assert_eq!(count::<production::LiveBody>(&mut app),0);
        }

        #[test]
        fn e191_cozy_real_book_local_padding_and_readable_type_roles() {
            let mut app = production_book_fixture();
            let world = app.world_mut();
            let book = world
                .query_filtered::<&Node, With<Book>>()
                .single(world)
                .unwrap();
            assert_eq!(book.padding.left, px(70.));
            assert_eq!(book.padding.right, px(58.));
            assert_eq!(book.width, px(560.));
            let (title, title_font) = world
                .query::<(Entity, &Text, &TextFont)>()
                .iter(world)
                .find_map(|(entity, text, font)| {
                    (text.0 == "EISPLANET").then_some((entity, font.font_size))
                })
                .expect("real localized home title");
            assert!(matches!(title_font, bevy::text::FontSize::Px(size) if size == 42.));
            let copy = world.get::<ChildOf>(title).unwrap().parent();
            let copy_node = world.get::<Node>(copy).unwrap();
            assert_eq!(copy_node.flex_basis, px(260.));
            assert_eq!(copy_node.max_width, percent(100.));
            let header = world.get::<ChildOf>(copy).unwrap().parent();
            let header_node = world.get::<Node>(header).unwrap();
            assert_eq!(header_node.flex_wrap, FlexWrap::Wrap);
            assert!(world.get::<Children>(header).unwrap().iter().any(|child| {
                world.get::<Node>(child).is_some_and(|node| {
                    node.width == px(96.) && node.height == px(96.) && node.flex_shrink == 0.
                })
            }));
            let mut captions = world
                .query_filtered::<(&Text, &TextFont, &TypeRole, &TextColor), With<theme::ButtonCaption>>();
            let mut found = 0;
            for (text, font, role, color) in captions.iter(world) {
                if text.0.chars().count() > 2 {
                    assert_eq!(
                        *role,
                        TypeRole::Heading,
                        "real action uses existing bold font"
                    );
                    assert!(matches!(font.font_size, bevy::text::FontSize::Px(size) if size == 18.));
                    assert_eq!(color.0, INK);
                    found += 1;
                }
            }
            assert!(found >= 5);
        }

        #[test]
        fn e191_cozy_real_home_host_join_native_keys_and_validation() {
            let mut app = production_book_fixture();
            assert_eq!(count::<MenuRoot>(&mut app), 1);
            assert_eq!(count::<Book>(&mut app), 1);
            assert_eq!(count::<MenuScroll>(&mut app), 1);
            for name in [
                MenuAction::OpenSolo,
                MenuAction::OpenCoop,
                MenuAction::Options,
                MenuAction::Report,
                MenuAction::Quit,
            ] {
                let entity = action(&mut app, name);
                assert!(app.world().get::<Button>(entity).is_some());
                assert!(app.world().get::<ButtonSkin>(entity).is_some());
                assert!(app.world().get::<TabIndex>(entity).is_some());
                assert!(app.world().get::<theme::StyledButton>(entity).is_none());
            }
            activate(&mut app, MenuAction::OpenCoop);
            activate(&mut app, MenuAction::OpenHost);
            assert_eq!(app.world().resource::<MenuState>().page, HomePage::Host);
            assert!(has_action(&mut app, MenuAction::LoadHost));
            activate(&mut app, MenuAction::AdvancedHost);
            let port = edit(&mut app, Field::Port, "abc");
            app.update();
            let load = action(&mut app, MenuAction::LoadHost);
            assert!(app.world().get::<FieldSkin>(port).unwrap().invalid);
            assert!(app.world().get::<TextInput>(port).is_some());
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(port));
            assert_eq!(app.world().get::<BorderColor>(port).unwrap(), &BorderColor::all(RUST));
            assert_eq!(app.world().get::<Outline>(port).unwrap().color, INK);
            let world=app.world_mut();
            let rings:Vec<_>=world.query::<(&Ring,&Pickable)>().iter(world).filter(|(ring,_)|ring.target==port).map(|(ring,pick)|(ring.picture,*pick)).collect();
            assert!(rings.iter().any(|(picture,_)|*picture==Picture::Focus));
            assert!(rings.iter().any(|(picture,_)|*picture==Picture::Error));
            assert!(rings.iter().all(|(_,pick)|!pick.is_hoverable&&!pick.should_block_lower));
            assert!(app.world().get::<InteractionDisabled>(load).is_some());
            assert!(app.world().get::<TabIndex>(load).is_none());
            activate(&mut app,MenuAction::LoadHost);
            assert!(app.world().resource::<NetRequests>().0.is_empty());
            edit(&mut app,Field::Port,"0");app.update();
            assert!(app.world().get::<InteractionDisabled>(load).is_none());
            activate(&mut app,MenuAction::OpenCreate);
            let host=action(&mut app,MenuAction::Host);
            assert!(app.world().get::<TabIndex>(host).is_some());
            activate(&mut app,MenuAction::Host);
            assert_eq!(app.world().resource::<NetRequests>().0,[NetRequest::Host{port:0}]);
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::Host);
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<MenuState>().page,HomePage::Coop);
            activate(&mut app, MenuAction::OpenJoin);
            let address = edit(&mut app, Field::Address, "localhost:7777");
            edit(&mut app, Field::Code, "ab-cd efgh");
            app.update();
            let join = action(&mut app, MenuAction::Join);
            assert!(app.world().get::<InteractionDisabled>(join).is_none());
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(address));
            activate(&mut app, MenuAction::Join);
            assert_eq!(
                app.world().resource::<NetRequests>().0.last(),
                Some(&NetRequest::Join {
                    address: "localhost:7777".into(),
                    code: "ABCDEFGH".into()
                })
            );
            *app.world_mut().resource_mut::<NetStatus>() = NetStatus::Connecting;
            app.update();
            assert!(!has_action(&mut app, MenuAction::Join));
            assert!(has_action(&mut app, MenuAction::Back));
            assert_eq!(count::<Field>(&mut app), 0);
            *app.world_mut().resource_mut::<NetStatus>() = NetStatus::Lost("fixture".into());
            app.update();
            let code = key(&mut app, field_key(Field::Code)).unwrap();
            assert_eq!(
                app.world().get::<EditableText>(code).unwrap().value(),
                "ab-cd efgh"
            );
            assert!(has_action(&mut app, MenuAction::Join));
            activate(&mut app, MenuAction::Back);
            let home_join = action(&mut app, MenuAction::OpenJoin);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(home_join));
            activate(&mut app, MenuAction::OpenJoin);
            let addr = key(&mut app, field_key(Field::Address)).unwrap();
            assert_eq!(
                app.world().get::<EditableText>(addr).unwrap().value(),
                "localhost:7777"
            );
        }

        #[test]
        fn e134_real_lunex_cockpit_comfort_controls_select_per_vehicle_restore_and_focus() {
            use crate::{ui::cockpit_settings::Control, vehicles::{cockpit::CockpitSettings, fleet::VehicleKind}};
            let mut app = production_book_fixture();
            app.init_resource::<CockpitSettings>()
                .add_systems(Update, crate::preferences::apply_cockpit_comfort.after(run_commands));
            let original = app.world().resource::<Preferences>().clone();
            activate(&mut app, MenuAction::Options);
            let height = MenuAction::Change(Setting::Cockpit(Control::SeatHeight), 1);
            let height_button = action(&mut app, height);
            assert!(app.world().get::<ButtonSkin>(height_button).is_some());
            assert!(app.world().get::<TabIndex>(height_button).is_some());
            app.world_mut().resource_mut::<InputFocus>().set(height_button, FocusCause::Navigated);
            activate(&mut app, height);
            let focused = action(&mut app, height);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(focused));
            assert_eq!(app.world().resource::<Preferences>().cockpit.trim(VehicleKind::GKlasse).y, 0.01);
            assert_eq!(app.world().resource::<CockpitSettings>().trim(VehicleKind::GKlasse).y, 0.01);
            activate(&mut app, MenuAction::Change(Setting::Cockpit(Control::Vehicle), 1));
            assert_eq!(app.world().resource::<Preferences>().cockpit_editor_vehicle, VehicleKind::Cessna);
            activate(&mut app, MenuAction::Change(Setting::Cockpit(Control::SeatForeAft), 1));
            activate(&mut app, MenuAction::Change(Setting::Cockpit(Control::Pitch), 1));
            activate(&mut app, MenuAction::Change(Setting::Cockpit(Control::FovOverride), 1));
            activate(&mut app, MenuAction::Change(Setting::Cockpit(Control::Fov), 1));
            let candidate = app.world().resource::<Preferences>().clone();
            assert_eq!(candidate.cockpit.trim(VehicleKind::Cessna).z, -0.01);
            assert_eq!(candidate.cockpit.pitch_trim_deg(VehicleKind::Cessna), 3.);
            assert_eq!(candidate.cockpit.fov_override(VehicleKind::Cessna), Some(80.));
            assert_eq!(candidate.cockpit.trim(VehicleKind::GKlasse).y, 0.01);
            assert_eq!(candidate.isolated_roundtrip().unwrap(), candidate);
            let reset = MenuAction::Change(Setting::Cockpit(Control::Reset), 1);
            assert!(!has_action(&mut app, MenuAction::Change(Setting::Cockpit(Control::Reset), -1)));
            activate(&mut app, reset);
            assert!(app.world().resource::<CockpitSettings>().is_default(VehicleKind::Cessna));
            assert_eq!(app.world().resource::<CockpitSettings>().trim(VehicleKind::GKlasse).y, 0.01);
            activate(&mut app, MenuAction::Back);
            assert_eq!(app.world().resource::<Preferences>(), &original);
            assert_eq!(app.world().resource::<CockpitSettings>(), &original.cockpit);
        }
        #[test]
        fn e237_settings_category_native_scroll_and_focus_preserve_draft(){
            use crate::preferences::LocalLanguage;
            use options::Category;
            let mut app=production_book_fixture();
            let original=app.world().resource::<Preferences>().clone();
            assert!(!allowed_action(Modal::None,MenuAction::SettingsCategory(Category::Language)));
            activate(&mut app,MenuAction::Options);
            assert_eq!(selected_settings_category(app.world()),Some(Category::Graphics));
            for c in Category::ALL{
                let entity=action(&mut app,MenuAction::SettingsCategory(c));
                assert!(app.world().get::<Button>(entity).is_some());
                assert!(app.world().get::<TabIndex>(entity).is_some());
                assert!(!app.world().get::<InteractionDisabled>(entity).is_some());
            }
            activate(&mut app,MenuAction::SettingsCategory(Category::Language));
            let (body,section)={
                let w=app.world_mut();
                let body=w.query_filtered::<Entity,With<MenuScroll>>().single(w).unwrap();
                let section=w.query::<(Entity,&SettingsSection)>().iter(w)
                    .find(|(_,s)|s.0==Category::Language).unwrap().0;
                let mut n=w.get_mut::<ComputedNode>(body).unwrap();
                n.size=Vec2::new(900.,400.);n.content_size=Vec2::new(900.,1800.);n.inverse_scale_factor=1.;
                w.entity_mut(body).insert((ScrollPosition::default(),UiGlobalTransform::from_xy(600.,400.)));
                w.get_mut::<ComputedNode>(section).unwrap().size=Vec2::new(900.,120.);
                w.entity_mut(section).insert(UiGlobalTransform::from_xy(600.,1000.));
                (body,section)
            };
            // Synthetic layout geometry ONLY for numeric CPU regression;
            // the actual native E237 capture exercises real UI coordinates.
            app.world_mut().run_system_once(navigate_settings_sections).unwrap();
            assert_eq!(app.world().get::<ScrollPosition>(body).unwrap().0.y,736.);
            assert_eq!(selected_settings_category(app.world()),None);
            assert_eq!(app.world().resource::<MenuState>().settings_jump,Some((Category::Language,true)));
            // A second call without new layout must neither accumulate the
            // scroll request nor transfer focus using stale geometry.
            app.world_mut().run_system_once(navigate_settings_sections).unwrap();
            assert_eq!(app.world().get::<ScrollPosition>(body).unwrap().0.y,736.);
            assert_eq!(app.world().resource::<MenuState>().settings_jump,Some((Category::Language,true)));
            {
                let w=app.world_mut();
                w.get_mut::<ComputedNode>(body).unwrap().scroll_position=Vec2::new(0.,736.);
                w.entity_mut(section).insert(UiGlobalTransform::from_xy(600.,264.));
            }
            app.world_mut().run_system_once(navigate_settings_sections).unwrap();
            assert_eq!(selected_settings_category(app.world()),Some(Category::Language));
            assert_eq!(app.world().resource::<MenuState>().settings_jump,None);
            app.world_mut().run_system_once(restore_focus).unwrap();
            let plus=action(&mut app,MenuAction::Change(Setting::Language,1));
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(plus));
            assert_eq!(app.world().resource::<Preferences>(),&original);
            assert_eq!(app.world().resource::<MenuState>().options_before.as_ref(),Some(&original));
            app.world_mut().run_system_once(paint_buttons).unwrap();
            let w=app.world_mut();
            let dots=w.query::<(&SettingsSelectedDot,&Visibility)>().iter(w).filter(|(_,v)|**v==Visibility::Inherited)
                .map(|(d,_)|d.0).collect::<Vec<_>>();
            assert_eq!(dots,vec![Category::Language]);
            assert_eq!(settings_jump_y(10.,200.,1200.,0.5,300.),Some(300.));
            assert_eq!(settings_jump_y(10.,200.,1200.,0.,300.),None);
            activate(&mut app,MenuAction::Change(Setting::Language,1));
            assert_eq!(app.world().resource::<Preferences>().language,LocalLanguage::En);
            assert!(has_action(&mut app,MenuAction::Change(Setting::Cockpit(crate::ui::cockpit_settings::Control::SeatHeight),1)));
            assert_eq!(selected_settings_category(app.world()),Some(Category::Language));
            activate(&mut app,MenuAction::Back);
            assert_eq!(app.world().resource::<Preferences>(),&original);
            assert_eq!(selected_settings_category(app.world()),None);
            assert_eq!(count::<SettingsJumpTab>(&mut app),0);
        }

        #[test]
        fn e191_cozy_settings_preserve_full_native_controls_fixed_footer_preview_and_draft() {
            use crate::audio::mixer::AudioRequests;
            let mut app = production_book_fixture();
            app.init_resource::<AudioRequests>()
                .add_systems(Update, publish_settings_preview.after(run_commands));
            let original = app.world().resource::<Preferences>().clone();
            activate(&mut app, MenuAction::Options);
            assert_eq!(count::<MenuRoot>(&mut app), 1);
            assert_eq!(count::<Book>(&mut app), 1);
            assert_eq!(count::<SettingsBook>(&mut app), 1);
            assert_eq!(count::<SettingsHeader>(&mut app), 1);
            assert_eq!(count::<SettingsFooter>(&mut app), 1);
            assert_eq!(count::<MenuScroll>(&mut app), 1);
            assert_eq!(app.world().resource::<MenuState>().modal, Modal::Settings);
            assert_eq!(
                app.world().resource::<MenuState>().options_before.as_ref(),
                Some(&original)
            );
            let (book, body, header, footer) = {
                let w = app.world_mut();
                let book = w
                    .query_filtered::<Entity, With<SettingsBook>>()
                    .single(w)
                    .unwrap();
                let body = w
                    .query_filtered::<Entity, With<MenuScroll>>()
                    .single(w)
                    .unwrap();
                let header = w
                    .query_filtered::<Entity, With<SettingsHeader>>()
                    .single(w)
                    .unwrap();
                let footer = w
                    .query_filtered::<Entity, With<SettingsFooter>>()
                    .single(w)
                    .unwrap();
                (book, body, header, footer)
            };
            let w = app.world();
            for entity in [body, header, footer] {
                assert_eq!(w.get::<ChildOf>(entity).unwrap().parent(), book);
            }
            assert!(w.get::<ShellPanel>(book).is_some());
            assert!(matches!(
                &w.get::<ImageNode>(book).unwrap().image_mode,
                NodeImageMode::Sliced(_)
            ));
            let node = w.get::<Node>(book).unwrap();
            assert_eq!(node.max_width, px(1080.));
            assert_eq!(node.height, px(680.));
            assert_eq!(node.padding.left, px(70.));
            assert_eq!(node.padding.right, px(58.));
            assert!(w.get::<ScrollArea>(body).is_some());
            assert!(w.get::<ScrollArea>(header).is_none());
            assert!(w.get::<ScrollArea>(footer).is_none());
            assert_eq!(w.get::<Node>(header).unwrap().flex_shrink, 0.);
            assert_eq!(w.get::<Node>(footer).unwrap().flex_shrink, 0.);
            let back = action(&mut app, MenuAction::Back);
            let apply = action(&mut app, MenuAction::ApplyOptions);
            let w = app.world();
            for entity in [back, apply] {
                let row = w.get::<ChildOf>(entity).unwrap().parent();
                assert_eq!(w.get::<ChildOf>(row).unwrap().parent(), footer);
                assert!(w.get::<ButtonSkin>(entity).is_some());
            }
            assert_eq!(w.resource::<InputFocus>().get(), Some(back));
            assert_eq!(
                w.resource::<AudioRequests>().queued_preview_gate(),
                Some(true)
            );
            // All 21 authentic settings have the exact existing action IDs,
            // including six preview buses. No Studio demo subset/second UI.
            let mut expected = 3+options::Category::ALL.len();
            assert!(has_action(&mut app, MenuAction::Bindings));
            for category in options::Category::ALL{
                assert!(has_action(&mut app,MenuAction::SettingsCategory(category)));
            }
            let mut preview_count = 0;
            for (setting, _) in options::SETTINGS {
                let plus = action(&mut app, MenuAction::Change(setting, 1));
                let w = app.world();
                assert!(w.get::<Button>(plus).is_some());
                assert!(w.get::<ButtonSkin>(plus).is_some());
                assert!(w.get::<TabIndex>(plus).is_some());
                assert!(!w.get::<InteractionDisabled>(plus).is_some());
                expected += 1;
                if setting.enabled(&original).is_none() && !setting.reset_action() {
                    let minus = action(&mut app, MenuAction::Change(setting, -1));
                    assert!(app.world().get::<ButtonSkin>(minus).is_some());
                    expected += 1;
                } else {
                    assert!(!has_action(&mut app, MenuAction::Change(setting, -1)));
                }
                if setting.preview_target().is_some() {
                    let preview = action(&mut app, MenuAction::Preview(setting));
                    assert!(app.world().get::<ButtonSkin>(preview).is_some());
                    expected += 1;
                    preview_count += 1;
                }
            }
            assert_eq!(preview_count, 6);
            assert_eq!(count::<MenuAction>(&mut app), expected);
            assert_eq!(count::<VolumeFill>(&mut app), 6);
            {
                let w = app.world_mut();
                let mut titles = w.query_filtered::<(&TypeRole, &TextFont), With<SettingTitle>>();
                assert_eq!(titles.iter(w).count(), options::SETTINGS.len());
                assert!(titles.iter(w).all(|(role,font)| *role == TypeRole::Heading && font.font_size == TextFont::from_font_size(18.).font_size));
            }
            {
                let w = app.world_mut();
                let mut groups = w.query::<&ResponsiveGroup>();
                assert_eq!(groups.iter(w).count(), options::Category::ALL.len());
                assert!(
                    groups
                        .iter(w)
                        .all(|g| g.min_column_width == SETTINGS_GRID_MIN)
                );
            }
            let prior = app.world().resource::<AudioRequests>().queued();
            for (setting, _) in options::SETTINGS
                .into_iter()
                .filter(|(s, _)| s.preview_target().is_some())
            {
                activate(&mut app, MenuAction::Preview(setting));
                assert_eq!(app.world().resource::<Preferences>(), &original);
                assert_eq!(
                    app.world()
                        .resource::<AudioRequests>()
                        .queued_preview_gate(),
                    Some(true)
                );
            }
            // Each actual Preview action queues one audition and the real
            // modal owner's per-frame heartbeat; nothing plays in CPU tests.
            assert_eq!(
                app.world().resource::<AudioRequests>().queued(),
                prior + 2 * preview_count
            );

            let master = action(&mut app, MenuAction::Change(Setting::Master, -1));
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(master, FocusCause::Navigated);
            activate(&mut app, MenuAction::Change(Setting::Master, -1));
            let actual = app.world().resource::<Preferences>().master;
            assert!(actual < original.master);
            {
                let w = app.world_mut();
                let mut q = w.query::<(&VolumeFill, &Node)>();
                let (_, meter) = q
                    .iter(w)
                    .find(|(fill, _)| fill.0 == Setting::Master)
                    .unwrap();
                assert_eq!(meter.width, percent(actual * 100.));
            }

            // A live language change reconstructs the existing book without
            // losing the scroll position, native focused key or draft owner.
            let body = {
                let w = app.world_mut();
                w.query_filtered::<Entity, With<MenuScroll>>()
                    .single(w)
                    .unwrap()
            };
            app.world_mut().get_mut::<ScrollPosition>(body).unwrap().0.y = 137.;
            let language = action(&mut app, MenuAction::Change(Setting::Language, 1));
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(language, FocusCause::Navigated);
            activate(&mut app, MenuAction::Change(Setting::Language, 1));
            let current = action(&mut app, MenuAction::Change(Setting::Language, 1));
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(current));
            assert_eq!(
                app.world().resource::<Preferences>().language,
                crate::preferences::LocalLanguage::En
            );
            assert_eq!(
                app.world().resource::<MenuState>().options_before.as_ref(),
                Some(&original)
            );
            let w = app.world_mut();
            assert_eq!(
                w.query_filtered::<&ScrollPosition, With<MenuScroll>>()
                    .single(w)
                    .unwrap()
                    .0
                    .y,
                137.
            );
            for label in [
                "Settings",
                "Language",
                "Graphics profile",
                "Cancel",
                "Apply",
            ] {
                assert!(
                    w.query::<&Text>().iter(w).any(|text| text.0 == label),
                    "missing live label {label}"
                );
            }
            // Verify Apply is still the authentic authorized native command,
            // without writing a personal preferences file in a CPU fixture.
            let apply = action(&mut app, MenuAction::ApplyOptions);
            app.world_mut().trigger(Activate { entity: apply });
            assert!(
                app.world()
                    .resource::<MenuState>()
                    .commands
                    .contains(&MenuAction::ApplyOptions)
            );
            app.world_mut().resource_mut::<MenuState>().commands.clear();
            activate(&mut app, MenuAction::Back);
            assert_eq!(app.world().resource::<Preferences>(), &original);
            assert_eq!(
                app.world()
                    .resource::<AudioRequests>()
                    .queued_preview_gate(),
                Some(false)
            );
            assert_eq!(count::<SettingsBook>(&mut app), 0);
            assert_eq!(count::<Book>(&mut app), 1);
            let options = action(&mut app, MenuAction::Options);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(options));
        }

        #[test]
        fn e191_cozy_real_pause_scroll_rebuild_and_modal_ownership() {
            let mut app = production_book_fixture();
            app.world_mut()
                .resource_mut::<NextState<GameState>>()
                .set(GameState::Playing);
            *app.world_mut().resource_mut::<Role>() = Role::Host;
            *app.world_mut().resource_mut::<HostInfo>() = HostInfo {
                port: Some(7777),
                code: Some("ABCD1234".into()),
            };
            *app.world_mut().resource_mut::<NetStatus>() = NetStatus::Connected;
            app.update();
            assert_eq!(count::<Book>(&mut app), 1);
            for name in [
                MenuAction::Resume,
                MenuAction::Options,
                MenuAction::Report,
                MenuAction::Save,
                MenuAction::Leave,
                MenuAction::CopyBoth,
                MenuAction::TunnelStart,
                MenuAction::NewInvite,
                MenuAction::ToggleTunnelHelp,
            ] {
                assert!(has_action(&mut app, name), "missing {name:?}");
            }
            let scroll = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<MenuScroll>>()
                    .single(world)
                    .unwrap()
            };
            assert!(app.world().get::<ScrollArea>(scroll).is_some());
            assert!(app.world().get::<ShellPanel>(scroll).is_none());
            app.world_mut()
                .get_mut::<ScrollPosition>(scroll)
                .unwrap()
                .0
                .y = 90.;
            *app.world_mut().resource_mut::<NetStatus>() = NetStatus::Waiting;
            app.update();
            let world = app.world_mut();
            assert_eq!(
                world
                    .query_filtered::<&ScrollPosition, With<MenuScroll>>()
                    .single(world)
                    .unwrap()
                    .0
                    .y,
                90.
            );
            let original = app.world().resource::<Preferences>().clone();
            activate(&mut app, MenuAction::Options);
            assert_eq!(count::<Book>(&mut app), 1);
            assert_eq!(count::<SettingsBook>(&mut app), 1);
            assert_eq!(count::<MenuRoot>(&mut app), 1);
            assert_eq!(app.world().resource::<MenuState>().modal, Modal::Settings);
            let back = action(&mut app, MenuAction::Back);
            assert!(app.world().get::<theme::StyledButton>(back).is_none());
            assert!(app.world().get::<ButtonSkin>(back).is_some());
            activate(&mut app, MenuAction::Change(Setting::Master, -1));
            assert_ne!(app.world().resource::<Preferences>(), &original);
            activate(&mut app, MenuAction::Back);
            assert_eq!(app.world().resource::<Preferences>(), &original);
            assert_eq!(count::<Book>(&mut app), 1);
            let options = action(&mut app, MenuAction::Options);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(options));

            activate(&mut app, MenuAction::Leave);
            assert_eq!(
                app.world().resource::<MenuState>().modal,
                Modal::ConfirmLeave
            );
            assert_eq!(count::<Book>(&mut app), 0);
            assert!(has_action(&mut app, MenuAction::LeaveNow));
            assert!(!has_action(&mut app, MenuAction::Resume));
            activate(&mut app, MenuAction::Back);
            *app.world_mut().resource_mut::<Role>() = Role::Guest;
            *app.world_mut().resource_mut::<NetStatus>() = NetStatus::Lost("fixture".into());
            app.world_mut().resource_mut::<Preferences>().language =
                crate::preferences::LocalLanguage::En;
            app.update();
            assert!(has_action(&mut app, MenuAction::Retry));
            assert!(!has_action(&mut app, MenuAction::Save));
            assert!(!has_action(&mut app, MenuAction::CopyBoth));
            let world = app.world_mut();
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|text| text.0 == "Reconnect")
            );
            // E187's exclusive modal owns the input in a real report. Its
            // presence hides the old AND the skinned session tree entirely.
            app.world_mut().resource_mut::<MenuState>().modal = Modal::Report;
            app.update();
            assert_eq!(count::<Book>(&mut app), 0);
            assert_eq!(count::<MenuRoot>(&mut app), 0);
            assert_eq!(count::<MenuAction>(&mut app), 0);
        }

        #[test]
        fn e191_cozy_art_paths_and_button_precedence() {
            assert_eq!(
                ASSETS[Picture::Book as usize],
                "studio/cozy/menus/fieldbook.png"
            );
            assert_eq!(
                ASSETS[Picture::Error as usize],
                "studio/cozy/menus/error-ring.png"
            );
            let unique: std::collections::BTreeSet<_> = ASSETS.into_iter().collect();
            assert_eq!(unique.len(), 14);
            assert!(
                unique
                    .iter()
                    .all(|p| p.starts_with("studio/cozy/menus/") && p.ends_with(".png"))
            );
            for style in [
                ButtonStyle::Primary,
                ButtonStyle::Secondary,
                ButtonStyle::Quiet,
                ButtonStyle::Danger,
                ButtonStyle::Selected,
            ] {
                assert_eq!(button_picture(style, true, true, true), Picture::Disabled);
                assert_eq!(button_picture(style, true, true, false), Picture::Down);
                assert_eq!(button_picture(style, true, false, false), Picture::Hot);
            }
            assert_eq!(
                button_picture(ButtonStyle::Primary, false, false, false),
                Picture::Primary
            );
            assert_eq!(
                button_picture(ButtonStyle::Secondary, false, false, false),
                Picture::Rest
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real menu observer, queue, status and Escape systems in the production
    // order. No window/renderer, network, clipboard, preferences file or
    // external test state. The settings values are edited by actual actions.
    fn reconnect_ui() -> App {
        let mut app=App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<GameState>()
            .insert_resource(Role::Guest)
            .insert_resource(NetStatus::Connected)
            .insert_resource(InputMode::Play)
            .init_resource::<MenuState>()
            .init_resource::<Inputs>()
            .init_resource::<NetRequests>()
            .init_resource::<HostInfo>()
            .init_resource::<HostTunnel>()
            .init_resource::<SaveNotice>()
            .init_resource::<Preferences>()
            .init_resource::<UiSignals>()
            .init_resource::<Time<Real>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<AppExit>()
            .add_observer(on_activate)
            .add_systems(OnEnter(GameState::Menu),enter_menu)
            .add_systems(OnEnter(GameState::Playing),enter_round)
            .add_systems(OnExit(GameState::Playing),leave_round)
            .add_systems(First,remember_mode)
            .add_systems(Update,(toggle_pause,sync_report_modal,follow_status,run_commands).chain());
        app.update();
        app.world_mut().resource_mut::<NextState<GameState>>().set(GameState::Playing);
        app.update();
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
        assert!(app.world().resource::<MenuState>().round_ui_active);
        app
    }
    fn reconnect_status(app:&mut App,status:NetStatus){
        *app.world_mut().resource_mut::<NetStatus>()=status;
        app.update();
    }
    fn activate_queued(app:&mut App,action:MenuAction){
        let button=app.world_mut().spawn(action).id();
        app.world_mut().trigger(Activate{entity:button});
        assert!(app.world().resource::<MenuState>().commands.contains(&action));
        let _=app.world_mut().despawn(button);
    }
    fn activate_action(app:&mut App,action:MenuAction){activate_queued(app,action);app.update();}
    fn press_escape(app:&mut App){
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.update();
        let mut keys=app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);keys.clear();
    }
    #[test]
    fn e233_settings_live_values_and_visible_escape_survive_real_menu_reconnect_sequence(){
        let mut app=reconnect_ui();
        let original=app.world().resource::<Preferences>().clone();
        reconnect_status(&mut app,NetStatus::Lost("fixture".into()));
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        assert!(app.world().resource::<MenuState>().opened_by_loss);
        activate_action(&mut app,MenuAction::Options);
        activate_action(&mut app,MenuAction::Change(Setting::Master,-1));
        activate_action(&mut app,MenuAction::Change(Setting::Motion,1));
        let live=app.world().resource::<Preferences>().clone();
        assert_ne!(live,original);
        assert_eq!(app.world().resource::<MenuState>().options_before.as_ref(),Some(&original));
        assert!(!app.world().resource::<MenuState>().opened_by_loss);
        reconnect_status(&mut app,NetStatus::Connecting);
        // The new-round snapshot entry path resets InputMode on a changed
        // frozen world even while Connecting. The conscious modal remains a
        // UI owner; follow_status must restore it with unchanged status too.
        *app.world_mut().resource_mut::<InputMode>()=InputMode::Play;
        app.update();
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        // Exercise the actual Bevy 0.20 same-state lifecycle:
        // begin_session_with_geometry sets Playing even when already Playing.
        *app.world_mut().resource_mut::<InputMode>()=InputMode::Play;
        app.world_mut().resource_mut::<NextState<GameState>>().set(GameState::Playing);
        app.update();
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::Settings);
        assert_eq!(*app.world().resource::<Preferences>(),live);
        reconnect_status(&mut app,NetStatus::Connected);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::Settings);
        assert_eq!(*app.world().resource::<Preferences>(),live);
        assert_eq!(app.world().resource::<MenuState>().options_before.as_ref(),Some(&original));
        // Now Escape is a deliberate cancellation of the still visible
        // settings dialog, not a rollback from a concealed modal in Play.
        press_escape(&mut app);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
        assert_eq!(*app.world().resource::<Preferences>(),original);
        assert!(app.world().resource::<MenuState>().options_before.is_none());
        press_escape(&mut app);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
        assert!(app.world().resource::<NetRequests>().0.is_empty());
    }
    #[test]
    fn e233_intentional_menu_then_new_guest_round_does_not_inherit_prior_dialog(){
        let mut app=reconnect_ui();
        press_escape(&mut app);
        activate_action(&mut app,MenuAction::Options);
        activate_action(&mut app,MenuAction::Change(Setting::Master,-1));
        let local_live=app.world().resource::<Preferences>().clone();
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::Settings);
        assert!(app.world().resource::<MenuState>().options_before.is_some());
        // Unlike a replacement snapshot's same-state Playing reentry, an
        // actual menu visit starts a distinct local UI lifecycle.
        app.world_mut().resource_mut::<NextState<GameState>>().set(GameState::Menu);
        app.update();
        assert!(!app.world().resource::<MenuState>().round_ui_active);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
        assert!(app.world().resource::<MenuState>().options_before.is_none());
        assert_eq!(*app.world().resource::<Preferences>(),local_live);
        app.world_mut().resource_mut::<NextState<GameState>>().set(GameState::Playing);
        app.update();
        assert!(app.world().resource::<MenuState>().round_ui_active);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
    }
    #[test]
    fn e233_same_frame_ready_and_conscious_activation_cannot_hide_new_settings(){
        let mut app=reconnect_ui();
        reconnect_status(&mut app,NetStatus::Lost("fixture".into()));
        activate_queued(&mut app,MenuAction::Options);
        // This is the real schedule race: Ready is observed before the
        // already queued Options action would be executed by run_commands.
        reconnect_status(&mut app,NetStatus::Connected);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::Settings);
        assert!(!app.world().resource::<MenuState>().opened_by_loss);
        assert!(app.world().resource::<MenuState>().options_before.is_some());
    }
    #[test]
    fn e233_closed_conscious_dialog_during_connection_is_not_untouched_loss_menu(){
        let mut app=reconnect_ui();
        reconnect_status(&mut app,NetStatus::Lost("fixture".into()));
        activate_action(&mut app,MenuAction::Options);
        activate_action(&mut app,MenuAction::Change(Setting::Master,-1));
        press_escape(&mut app);
        assert_eq!(app.world().resource::<MenuState>().modal,Modal::None);
        assert!(!app.world().resource::<MenuState>().opened_by_loss);
        reconnect_status(&mut app,NetStatus::Connecting);
        reconnect_status(&mut app,NetStatus::Connected);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
        press_escape(&mut app);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
        // An untouched genuinely automatic loss menu, by contrast, must
        // still resume normally once the host confirms its connection.
        reconnect_status(&mut app,NetStatus::Lost("second fixture".into()));
        assert!(app.world().resource::<MenuState>().opened_by_loss);
        reconnect_status(&mut app,NetStatus::Connecting);
        reconnect_status(&mut app,NetStatus::Connected);
        assert_eq!(*app.world().resource::<InputMode>(),InputMode::Play);
        assert!(!app.world().resource::<MenuState>().opened_by_loss);
    }
    #[test]
    fn reconnect_only_resumes_the_automatic_disconnect_menu() {
        for modal in [Modal::None,Modal::Settings,Modal::Production,Modal::Research,Modal::Report,Modal::ConfirmLeave,Modal::ConfirmSave] {
            let mut app=App::new();
            app.insert_resource(State::new(GameState::Playing))
                .insert_resource(Role::Guest)
                .insert_resource(NetStatus::Lost("fixture".into()))
                .insert_resource(InputMode::Play)
                .init_resource::<MenuState>()
                .init_resource::<UiSignals>()
                .add_systems(Update,follow_status);
            app.update();
            assert_eq!(*app.world().resource::<InputMode>(),InputMode::Menu);
            assert!(app.world().resource::<MenuState>().opened_by_loss);
            app.world_mut().resource_mut::<MenuState>().modal=modal;
            *app.world_mut().resource_mut::<NetStatus>()=NetStatus::Connected;
            app.update();
            let state=app.world().resource::<MenuState>();
            assert_eq!(state.modal,modal);
            assert!(!state.opened_by_loss);
            assert_eq!(*app.world().resource::<InputMode>(),if modal==Modal::None{InputMode::Play}else{InputMode::Menu});
        }
    }

    #[test]
    fn report_only_from_home_or_pause_and_blocks_all_invites() {
        assert!(!allowed_page_action(Modal::None,HomePage::Home,GameState::Menu,MenuAction::Production));
        assert!(allowed_page_action(Modal::None,HomePage::Home,GameState::Playing,MenuAction::Production));
        assert!(allowed_action(Modal::Production,MenuAction::Back));
        for action in [MenuAction::Resume,MenuAction::Report,MenuAction::Save,MenuAction::CopyBoth,MenuAction::Options]{
            assert!(!allowed_action(Modal::Production,action));
        }
        assert!(allowed_page_action(Modal::None,HomePage::Home,GameState::Menu,MenuAction::Report));
        assert!(allowed_page_action(Modal::None,HomePage::Home,GameState::Playing,MenuAction::Report));
        assert!(!allowed_page_action(Modal::None,HomePage::Join,GameState::Menu,MenuAction::Report));
        for action in [MenuAction::Report,MenuAction::CopyBoth,MenuAction::Host,MenuAction::Join,MenuAction::Resume,MenuAction::Quit,MenuAction::Back] {
            assert!(!allowed_action(Modal::Report,action));
        }
    }
    #[test]
    fn e233_actual_modal_owner_gates_local_preview_only_during_settings() {
        use crate::audio::mixer::AudioRequests;
        let mut app=App::new();
        app.init_resource::<MenuState>()
            .init_resource::<InputMode>()
            .init_resource::<AudioRequests>()
            .add_systems(Update,publish_settings_preview);
        for (modal, mode, expected) in [
            (Modal::None,InputMode::Menu,false),
            (Modal::Settings,InputMode::Menu,true),
            (Modal::Settings,InputMode::Play,false),
            (Modal::Settings,InputMode::Photo,false),
            (Modal::Report,InputMode::Menu,false),
            (Modal::ConfirmSave,InputMode::Menu,false),
            (Modal::ConfirmLeave,InputMode::Menu,false),
        ] {
            app.world_mut().resource_mut::<MenuState>().modal=modal;
            *app.world_mut().resource_mut::<InputMode>()=mode;
            app.world_mut().run_schedule(Update);
            assert_eq!(app.world().resource::<AudioRequests>().queued_preview_gate(),Some(expected));
        }
    }
    #[test]
    fn dialoge_lassen_keine_hintergrundaktionen_durch() {
        for action in [
            MenuAction::Solo,
            MenuAction::Join,
            MenuAction::Host,
            MenuAction::Quit,
            MenuAction::Resume,
        ] {
            assert!(!allowed_action(Modal::Settings, action));
            assert!(!allowed_action(Modal::ConfirmSave, action));
        }
        assert!(allowed_action(Modal::Settings, MenuAction::Back));
        assert!(allowed_action(Modal::ConfirmSave, MenuAction::SaveNow));
    }
    #[test]
    fn getrennte_routen_lassen_keine_fremde_aktion_durch() {
        assert!(allowed_page_action(
            Modal::None,
            HomePage::Coop,
            GameState::Menu,
            MenuAction::OpenJoin
        ));
        assert!(allowed_page_action(
            Modal::None,
            HomePage::Join,
            GameState::Menu,
            MenuAction::Back
        ));
        assert!(!allowed_page_action(
            Modal::None,
            HomePage::Join,
            GameState::Menu,
            MenuAction::Host
        ));
        assert!(!allowed_page_action(
            Modal::None,
            HomePage::Host,
            GameState::Menu,
            MenuAction::Join
        ));
        assert!(!allowed_page_action(
            Modal::None,
            HomePage::Home,
            GameState::Menu,
            MenuAction::Back
        ));
    }
    #[test]
    fn ungueltiger_code_und_reparierte_einladung() {
        let mut input = Inputs::default();
        input.address = "localhost:7777".into();
        input.code = "00000000".into();
        assert!(input.join().is_err());
        input.code = "ab-cd efgh".into();
        assert_eq!(
            input.join().unwrap(),
            NetRequest::Join {
                address: "localhost:7777".into(),
                code: "ABCDEFGH".into()
            }
        );
        input.address = "ftp://invalid".into();
        assert!(input.join().is_err());
    }
    #[test]
    fn demo_und_sitzungsargumente_kombinieren() {
        let parse = |s: &str| {
            parse_start_args(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        };
        assert_eq!(parse("--demo"), Ok(None));
        assert_eq!(parse("--demo --host 8090"), Ok(Some(StartArgs::Host(8090))));
        assert_eq!(
            parse("--host --demo"),
            Ok(Some(StartArgs::Host(DEFAULT_PORT)))
        );
        assert!(parse("--join localhost:7777").is_err());
        assert_eq!(
            parse("--load-save test.eis --host 0"),
            Ok(Some(StartArgs::Load {
                path: "test.eis".into(),
                port: Some(0)
            }))
        );
        assert_eq!(
            parse("--load-save test.eis --solo"),
            Ok(Some(StartArgs::Load {
                path: "test.eis".into(),
                port: None
            }))
        );
        assert!(parse("--load-save").is_err());
        assert!(parse("--load-save test.eis --join address code").is_err());
    }

    #[test]
    fn einfuegen_verteilt_adresse_und_code() {
        let address = "https://example.trycloudflare.com";
        assert_eq!(
            split_paste(Field::Address, &format!("{address}  ABCD1234\r\n")),
            (address.to_string(), Some("ABCD1234".to_string()))
        );
        assert_eq!(
            split_paste(Field::Code, "ABCD 1234"),
            ("ABCD1234".to_string(), None)
        );
    }
}
