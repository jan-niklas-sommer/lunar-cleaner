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
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, TextCursorStyle, TextEdit},
    ui::{InteractionDisabled, Pressed},
    ui_widgets::{Activate, Button, ScrollArea, TextInput},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    balancing::Balancing,
    input::InputMode,
    menu::{
        home,
        options::{self, Setting},
        widgets::{self, ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    net::{
        sync::{HostInfo, NetRequest, NetRequests, NetStatus},
        tunnel::{Tunnel, TunnelStatus, hide_window},
    },
    palette,
    preferences::Preferences,
    save::SaveNotice,
    session::{GameState, Role, SimSet, begin_session, types::PlayerId},
};

/// Vorgeschlagener lokaler Port. 0 nimmt einen freien.
const DEFAULT_PORT: u16 = 7777;
/// Ersatz für Startargumente, gleiche Schreibweise.
const START_VARIABLE: &str = "EISPLANET_START";

const SHADE: Color = Color::srgba(0.03, 0.04, 0.09, 0.6);
const PANEL: Color = widgets::PANEL;
const FIELD: Color = Color::srgb(0.12, 0.15, 0.26);
const BUTTON: Color = widgets::BUTTON;
const BUTTON_HOVER: Color = widgets::FOCUS;
const BUTTON_PRESSED: Color = widgets::WARM;
const DIM: Color = Color::srgb(0.68, 0.74, 0.86);
const WARNING: Color = Color::srgb(1.0, 0.62, 0.42);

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

pub struct SessionMenuPlugin;

impl Plugin for SessionMenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TabNavigationPlugin>() {
            app.add_plugins(TabNavigationPlugin);
        }
        app.init_resource::<Inputs>()
            .init_resource::<MenuState>()
            .init_resource::<UiSignals>()
            .init_resource::<HostTunnel>()
            .add_observer(on_activate)
            .add_systems(
                OnEnter(GameState::Menu),
                (enter_menu, refresh_save_header).chain(),
            )
            .add_systems(OnEnter(GameState::Playing), enter_round)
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
                    follow_status,
                    read_fields,
                    paste,
                    submit_with_enter,
                    run_commands,
                    log_invite,
                    rebuild,
                    restore_focus,
                    tint_buttons,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, free_cursor)
            .add_systems(Last, stop_tunnel_on_exit);
    }
}

// ------------------------------------------------------------------- Zustand

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Port,
    Address,
    Code,
}

#[derive(Resource, Clone, Debug)]
struct Inputs {
    port: String,
    address: String,
    code: String,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT.to_string(),
            address: String::new(),
            code: String::new(),
        }
    }
}

impl Inputs {
    fn get(&self, field: Field) -> &str {
        match field {
            Field::Port => &self.port,
            Field::Address => &self.address,
            Field::Code => &self.code,
        }
    }

    fn get_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Port => &mut self.port,
            Field::Address => &mut self.address,
            Field::Code => &mut self.code,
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

    fn host(&self) -> Result<NetRequest, String> {
        Ok(NetRequest::Host { port: self.port()? })
    }

    fn join(&self) -> Result<NetRequest, String> {
        let address = self.address.trim().to_string();
        let code = self.code.trim().to_ascii_uppercase();
        if address.is_empty() || code.is_empty() {
            return Err("Bitte Adresse und Code des Hosts eingeben.".into());
        }
        Ok(NetRequest::Join { address, code })
    }
}

/// Knöpfe und ihre Wirkung.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    Solo,
    Host,
    Join,
    Save,
    LoadSolo,
    LoadHost,
    Options,
    Change(Setting, i8),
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

#[derive(Resource, Default)]
struct MenuState {
    modal: Modal,
    focus_target: Option<String>,
    save_preview: Option<String>,
    save_problem: Option<String>,
    options_before: Option<Preferences>,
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
    paste: Option<(Field, Pasted)>,
    /// Mit `--host` gestartet: Einladungscode ins Log schreiben
    log_code: bool,
    auto_save: Option<(PathBuf, u32)>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    #[default]
    None,
    Settings,
    ConfirmSave,
    ConfirmLeave,
}

fn action_key(action: MenuAction) -> String {
    format!("menu:{action:?}")
}
fn field_key(field: Field) -> String {
    format!("field:{field:?}")
}

fn refresh_save_header(world: &mut World) {
    let path = crate::save::default_path();
    let preview = path.and_then(|path| {
        if path.exists() {
            crate::save::inspect(world, &path).map(Some)
        } else {
            Ok(None)
        }
    });
    let mut state = world.resource_mut::<MenuState>();
    match preview {
        Ok(label) => {
            state.save_preview = label;
            state.save_problem = None;
        }
        Err(error) => {
            state.save_preview = None;
            state.save_problem = Some(error);
        }
    }
}

/// Tunnel des Hosts. Endet mit der Runde oder dem Spiel.
#[derive(Resource, Default)]
struct HostTunnel(Tunnel);

fn remember_mode(mode: Res<InputMode>, mut state: ResMut<MenuState>) {
    state.previous = *mode;
}

fn enter_menu(mut mode: ResMut<InputMode>) {
    *mode = InputMode::Menu;
}

fn enter_round(mut mode: ResMut<InputMode>, mut state: ResMut<MenuState>) {
    *mode = InputMode::Play;
    state.notice = None;
    state.opened_by_loss = false;
    state.modal = Modal::None;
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
    game: Res<State<GameState>>,
    mut mode: ResMut<InputMode>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    if state.modal != Modal::None {
        state.commands.push(MenuAction::Back);
        signals.emit(UiSignal::Back);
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
    if *last == *status {
        return;
    }
    *last = status.clone();
    if matches!(*status, NetStatus::Lost(_)) {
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
            if *mode == InputMode::Menu {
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
        Ok(Some(StartArgs::Solo)) => state.commands.push(MenuAction::Solo),
        Ok(Some(StartArgs::Host(port))) => {
            inputs.port = port.to_string();
            state.log_code = true;
            state.commands.push(MenuAction::Host);
        }
        Ok(Some(StartArgs::Join { address, code })) => {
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

fn on_activate(
    event: On<Activate>,
    buttons: Query<&MenuAction>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    if let Ok(action) = buttons.get(event.entity) {
        let allowed = match state.modal {
            Modal::None => !matches!(
                action,
                MenuAction::Change(..)
                    | MenuAction::SaveNow
                    | MenuAction::LeaveNow
                    | MenuAction::Back
                    | MenuAction::ApplyOptions
            ),
            Modal::Settings => matches!(
                action,
                MenuAction::Change(..) | MenuAction::Back | MenuAction::ApplyOptions
            ),
            Modal::ConfirmSave => matches!(action, MenuAction::SaveNow | MenuAction::Back),
            Modal::ConfirmLeave => matches!(action, MenuAction::LeaveNow | MenuAction::Back),
        };
        if allowed {
            state.commands.push(*action);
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
        Some(Field::Port) => state.commands.push(MenuAction::Host),
        Some(_) => state.commands.push(MenuAction::Join),
        None => {}
    }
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
) {
    if state.commands.is_empty() {
        return;
    }
    for action in std::mem::take(&mut state.commands) {
        state.notice = None;
        save_notice.0 = None;
        let action = match action {
            MenuAction::Retry => state.last_attempt.unwrap_or(MenuAction::Join),
            action => action,
        };
        match action {
            MenuAction::Solo => commands.queue(|world: &mut World| {
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |time| time.as_nanos() as u64);
                begin_session(world, Role::Solo, PlayerId::HOST, Balancing::load(), seed);
            }),
            MenuAction::Save => {
                if crate::save::default_path().is_ok_and(|p| p.exists()) {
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
                state.modal = Modal::None;
                state.focus_target = Some(action_key(MenuAction::Save));
                requests.0.push(NetRequest::Save {
                    path: None,
                    exit_after: false,
                });
            }
            MenuAction::Options => {
                state.options_before = Some(prefs.clone());
                state.modal = Modal::Settings;
                state.focus_target = Some(action_key(MenuAction::Back));
            }
            MenuAction::Change(setting, d) => {
                setting.adjust(&mut prefs, d);
            }
            MenuAction::ApplyOptions => match prefs.save() {
                Ok(()) => {
                    state.modal = Modal::None;
                    state.options_before = None;
                    state.focus_target = Some(action_key(MenuAction::Options));
                    state.notice = Some("Einstellungen gespeichert.".into());
                }
                Err(error) => {
                    state.notice = Some(format!("Einstellungen: {error}"));
                    signals.emit(UiSignal::Reject);
                }
            },
            MenuAction::Back => {
                let old = state.modal;
                if old == Modal::Settings
                    && let Some(previous) = state.options_before.take()
                {
                    *prefs = previous;
                }
                state.modal = Modal::None;
                state.focus_target = Some(action_key(match old {
                    Modal::Settings => MenuAction::Options,
                    Modal::ConfirmSave => MenuAction::Save,
                    Modal::ConfirmLeave => MenuAction::Leave,
                    _ => MenuAction::Resume,
                }));
            }
            MenuAction::LoadSolo => requests.0.push(NetRequest::Load {
                path: None,
                port: None,
            }),
            MenuAction::LoadHost => match inputs.port() {
                Ok(port) => requests.0.push(NetRequest::Load {
                    path: None,
                    port: Some(port),
                }),
                Err(error) => state.notice = Some(error),
            },
            MenuAction::Host | MenuAction::Join => {
                state.last_attempt = Some(action);
                let request = if action == MenuAction::Host {
                    inputs.host()
                } else {
                    inputs.join()
                };
                match request {
                    Ok(request) => requests.0.push(request),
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
                    copy(&mut commands, text);
                    state.notice = Some("Kopiert.".into());
                }
            }
            MenuAction::Retry => {}
        }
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

/// Fängt das Einfügen der Textfelder ab und reicht den Systemtext nach.
fn paste(mut fields: Query<(&Field, &mut EditableText)>, mut state: ResMut<MenuState>) {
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
            for (field, mut text) in &mut fields {
                if *field == target {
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

fn copy(commands: &mut Commands, text: String) {
    if cfg!(windows) {
        thread::spawn(move || {
            let mut command = Command::new("clip");
            command.stdin(Stdio::piped()).stdout(Stdio::null());
            hide_window(&mut command);
            let written = command.spawn().and_then(|mut child| {
                if let Some(mut stdin) = child.stdin.take() {
                    stdin.write_all(text.as_bytes())?;
                }
                child.wait()
            });
            if let Err(error) = written {
                warn!("Kopieren fehlgeschlagen: {error}");
            }
        });
    } else {
        commands.queue(move |world: &mut World| {
            if let Some(mut clipboard) = world.get_resource_mut::<Clipboard>() {
                let _ = clipboard.set_text(text);
            }
        });
    }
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
    modal: Modal,
    prefs: Preferences,
    save_preview: Option<String>,
    save_problem: Option<String>,
}

#[derive(Component)]
struct MenuRoot;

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
    fields: Query<&Field>,
    widget_keys: Query<&WidgetKey>,
    roots: Query<Entity, With<MenuRoot>>,
) {
    let main = *game.get() == GameState::Menu;
    let view = (main || *mode == InputMode::Menu).then(|| View {
        main,
        role: *role,
        status: status.clone(),
        port: host.port,
        code: host.code.clone(),
        tunnel: tunnel.0.status(),
        notice: state.notice.clone().or_else(|| save_notice.0.clone()),
        can_retry: state.last_attempt.is_some(),
        modal: state.modal,
        prefs: prefs.clone(),
        save_preview: state.save_preview.clone(),
        save_problem: state.save_problem.clone(),
    });
    if *shown == view {
        return;
    }
    shown.clone_from(&view);
    let focused = focus
        .get()
        .and_then(|entity| fields.get(entity).ok())
        .copied();
    if state.focus_target.is_none() {
        state.focus_target = focus
            .get()
            .and_then(|entity| widget_keys.get(entity).ok())
            .map(|key| key.0.clone());
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(view) = view else {
        return;
    };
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
                ..default()
            },
            BackgroundColor(SHADE),
        ))
        .with_children(|root| {
            root.spawn((
                ShellPanel,
                ScrollArea,
                Node {
                    width: px(780.),
                    max_width: percent(96.),
                    max_height: percent(94.),
                    overflow: Overflow::scroll_y(),
                    padding: px(17.).all(),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.),
                    ..default()
                },
                BackgroundColor(PANEL),
            ))
            .with_children(|panel| match view.modal {
                Modal::Settings => settings_menu(panel, &view),
                Modal::ConfirmSave => confirm_menu(
                    panel,
                    "Spielstand ersetzen?",
                    "Der vorhandene lokale Spielstand wird durch den aktuellen Stand ersetzt.",
                    MenuAction::SaveNow,
                ),
                Modal::ConfirmLeave => confirm_menu(
                    panel,
                    "Runde verlassen?",
                    if view.role == Role::Host {
                        "Der Mitspieler wird getrennt. Nur ein gespeicherter Stand bleibt erhalten."
                    } else if view.role == Role::Guest {
                        "Die Runde des Hosts läuft ohne dich weiter."
                    } else {
                        "Nicht gespeicherter Fortschritt geht verloren."
                    },
                    MenuAction::LeaveNow,
                ),
                Modal::None if view.main => main_menu(panel, &view, &inputs, focused),
                Modal::None => pause_menu(panel, &view),
            });
        });
}

fn main_menu(
    panel: &mut ChildSpawnerCommands,
    view: &View,
    inputs: &Inputs,
    focused: Option<Field>,
) {
    label(panel, "EISPLANET", 32., Color::WHITE);
    label(panel, home::SUBTITLE, 14., widgets::ICE);
    if view.status == NetStatus::Connecting {
        label(
            panel,
            "Verbindung wird aufgebaut …",
            18.,
            palette::ACCENT_TEAL,
        );
        row(panel, |row| button(row, "Abbrechen", MenuAction::Leave));
        return;
    }
    if let NetStatus::Lost(cause) = &view.status {
        label(
            panel,
            format!("Verbindung fehlgeschlagen: {cause}"),
            16.,
            WARNING,
        );
        if view.can_retry {
            row(panel, |row| {
                button(row, "Erneut verbinden", MenuAction::Retry);
            });
        }
    }
    notice(panel, view);
    row(panel, |row| {
        button(row, "Solo spielen", MenuAction::Solo);
        if view.save_preview.is_some() {
            button(row, "Spielstand solo laden", MenuAction::LoadSolo);
        }
        button(row, "Einstellungen", MenuAction::Options);
        button(row, "Beenden", MenuAction::Quit);
    });

    if let Some(summary) = &view.save_preview {
        label(panel, summary.clone(), 14., widgets::ICE);
    }
    if let Some(problem) = &view.save_problem {
        label(
            panel,
            format!("Spielstand nicht ladbar: {problem}"),
            14.,
            WARNING,
        );
    }
    label(panel, "Hosten", 20., widgets::ICE);
    field(panel, "Port", Field::Port, inputs, focused);
    row(panel, |row| {
        button(row, "Runde hosten", MenuAction::Host);
        if view.save_preview.is_some() {
            button(row, "Spielstand hosten", MenuAction::LoadHost);
        }
    });
    label(
        panel,
        "Adresse und Einladungscode stehen danach im Spiel unter Escape.",
        14.,
        DIM,
    );

    label(panel, "Beitreten", 22., palette::ACCENT_TEAL);
    field(panel, "Adresse", Field::Address, inputs, focused);
    field(panel, "Code", Field::Code, inputs, focused);
    row(panel, |row| button(row, "Beitreten", MenuAction::Join));
    label(panel, JOIN_HELP, 14., DIM);
    label(panel, TUNNEL_HELP, 14., DIM);
}

fn pause_menu(panel: &mut ChildSpawnerCommands, view: &View) {
    label(panel, "Pause", 30., Color::WHITE);
    let (text, color) = match (&view.status, view.role) {
        (_, Role::Solo) => ("Solo-Runde".to_string(), DIM),
        (NetStatus::Offline, _) => ("Nicht verbunden".into(), DIM),
        (NetStatus::Waiting, _) => ("Wartet auf den Mitspieler".into(), DIM),
        (NetStatus::Connecting, _) => ("Verbindung wird aufgebaut …".into(), DIM),
        (NetStatus::Connected, Role::Host) => ("Mitspieler verbunden".into(), palette::ACCENT_TEAL),
        (NetStatus::Connected, _) => ("Mit dem Host verbunden".into(), palette::ACCENT_TEAL),
        (NetStatus::Lost(cause), _) => (format!("Verbindung unterbrochen: {cause}"), WARNING),
    };
    label(panel, text, 17., color);
    row(panel, |row| {
        button(row, "Weiter", MenuAction::Resume);
        button(row, "Einstellungen", MenuAction::Options);
        if view.role == Role::Guest && matches!(view.status, NetStatus::Lost(_)) {
            button(row, "Erneut verbinden", MenuAction::Retry);
        }
        button(row, "Runde verlassen", MenuAction::Leave);
    });
    if view.role != Role::Guest {
        row(panel, |row| {
            button(row, "Spielstand speichern/ersetzen", MenuAction::Save)
        });
        label(
            panel,
            "Ein lokaler Speicherplatz. Zum Laden zuerst ins Hauptmenü.",
            14.,
            DIM,
        );
    }
    if view.role == Role::Host {
        host_section(panel, view);
    }
    if view.role != Role::Solo {
        label(panel, "Koop läuft im Menü weiter.", 14., widgets::WARM);
    }
    notice(panel, view);
    label(panel, "Tasten", 18., widgets::ICE);
    label(panel, KEYS_HELP, 14., DIM);
}

fn host_section(panel: &mut ChildSpawnerCommands, view: &View) {
    label(panel, "Einladung", 20., palette::ACCENT_TEAL);
    let code = view.code.as_deref().unwrap_or("abgelaufen");
    label(panel, format!("Code: {code}"), 20., Color::WHITE);
    if let Some(port) = view.port {
        label(
            panel,
            format!("Port {port} · auf diesem Rechner: 127.0.0.1:{port}"),
            15.,
            DIM,
        );
    }
    let (text, color) = match &view.tunnel {
        TunnelStatus::Off => ("Tunnel aus: nur auf diesem Rechner erreichbar".into(), DIM),
        TunnelStatus::Missing => (
            "cloudflared fehlt. Installation siehe unten, danach erneut starten.".into(),
            WARNING,
        ),
        TunnelStatus::Starting => ("Tunnel startet …".into(), DIM),
        TunnelStatus::Running(address) => (format!("Adresse: {address}"), Color::WHITE),
        TunnelStatus::Failed(cause) => (format!("Tunnel fehlgeschlagen: {cause}"), WARNING),
        TunnelStatus::Ended(cause) => (
            format!("Tunnel beendet, die alte Adresse gilt nicht mehr: {cause}"),
            WARNING,
        ),
    };
    label(panel, text, 16., color);
    row(panel, |row| {
        if matches!(
            view.tunnel,
            TunnelStatus::Starting | TunnelStatus::Running(_)
        ) {
            button(row, "Tunnel stoppen", MenuAction::TunnelStop);
        } else if view.port.is_some() {
            button(row, "Tunnel starten", MenuAction::TunnelStart);
        }
        button(row, "Neue Einladung", MenuAction::NewInvite);
    });
    row(panel, |row| {
        if view.port.is_some() {
            button(row, "Adresse kopieren", MenuAction::CopyAddress);
        }
        if view.code.is_some() {
            button(row, "Code kopieren", MenuAction::CopyCode);
        } else {
            disabled_button(row, "Kein gültiger Code");
        }
        if view.port.is_some() && view.code.is_some() {
            button(row, "Beides kopieren", MenuAction::CopyBoth);
        }
    });
    label(panel, TUNNEL_HELP, 14., DIM);
}

fn confirm_menu(panel: &mut ChildSpawnerCommands, title: &str, text: &str, action: MenuAction) {
    label(panel, title, 30., Color::WHITE);
    label(panel, text, 16., widgets::WARM);
    row(panel, |row| {
        button(row, "Abbrechen", MenuAction::Back);
        button(row, "Bestätigen", action);
    });
}
fn settings_menu(panel: &mut ChildSpawnerCommands, view: &View) {
    label(panel, "Einstellungen", 28., Color::WHITE);
    label(
        panel,
        "Nur auf diesem Rechner. Lautstärke-Vorschau sofort. Abbrechen stellt die alten Werte wieder her.",
        14.,
        DIM,
    );
    for chunk in options::SETTINGS.chunks(2) {
        row(panel, |row| {
            for (setting, title) in chunk {
                row.spawn(Node {
                    width: px(365.),
                    column_gap: px(4.),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|item| {
                    label(
                        item,
                        format!("{} · {}", title, setting.value(&view.prefs)),
                        15.,
                        Color::WHITE,
                    );
                    if setting.toggle() {
                        button(item, "Umschalten", MenuAction::Change(*setting, 1));
                    } else {
                        button(item, "−", MenuAction::Change(*setting, -1));
                        button(item, "+", MenuAction::Change(*setting, 1));
                    }
                });
            }
        });
    }
    notice(panel, view);
    row(panel, |row| {
        button(row, "Abbrechen", MenuAction::Back);
        button(row, "Übernehmen", MenuAction::ApplyOptions);
    });
}
fn notice(panel: &mut ChildSpawnerCommands, view: &View) {
    if let Some(text) = &view.notice {
        label(panel, text.clone(), 16., WARNING);
    }
}

fn label(parent: &mut ChildSpawnerCommands, text: impl Into<String>, size: f32, color: Color) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(color),
    ));
}

fn row(parent: &mut ChildSpawnerCommands, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn(Node {
            column_gap: px(10.),
            row_gap: px(8.),
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(content);
}

fn button(parent: &mut ChildSpawnerCommands, text: &str, action: MenuAction) {
    parent
        .spawn((
            Button,
            action,
            WidgetKey(action_key(action)),
            Hovered::default(),
            TabIndex(0),
            Node {
                padding: UiRect::axes(px(13.), px(6.)),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BorderColor::all(Color::NONE),
            BackgroundColor(BUTTON),
        ))
        .with_children(|button| label(button, text, 17., Color::WHITE));
}

fn disabled_button(parent: &mut ChildSpawnerCommands, text: &str) {
    parent
        .spawn((
            Button,
            InteractionDisabled,
            Node {
                padding: UiRect::axes(px(13.), px(6.)),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BackgroundColor(FIELD),
            BorderColor::all(DIM),
        ))
        .with_children(|button| label(button, text, 16., DIM));
}
fn field(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    field: Field,
    inputs: &Inputs,
    focused: Option<Field>,
) {
    row(parent, |row| {
        row.spawn((
            Text::new(text),
            TextFont::from_font_size(16.),
            TextColor(DIM),
            Node {
                width: px(80.),
                ..default()
            },
        ));
        let (width, max) = match field {
            Field::Port => (110., 5),
            Field::Address => (600., 200),
            Field::Code => (200., 16),
        };
        let mut input = row.spawn((
            TextInput,
            EditableText {
                max_characters: Some(max),
                ..EditableText::new(inputs.get(field))
            },
            TextCursorStyle::default(),
            TextLayout::no_wrap(),
            TextFont::from_font_size(17.),
            TextColor(Color::WHITE),
            field,
            WidgetKey(field_key(field)),
            TabIndex(0),
            Node {
                width: px(width),
                padding: px(7.).all(),
                overflow: Overflow::clip_x(),
                border: UiRect::all(px(2.)),
                ..default()
            },
            BorderColor::all(Color::NONE),
            BackgroundColor(FIELD),
        ));
        if focused == Some(field) {
            input.insert(AutoFocus);
        }
    });
}

fn restore_focus(
    mut state: ResMut<MenuState>,
    mut focus: ResMut<InputFocus>,
    keys: Query<(Entity, &WidgetKey)>,
) {
    if let Some(target) = state.focus_target.take()
        && let Some((entity, _)) = keys.iter().find(|(_, key)| key.0 == target)
    {
        focus.set(entity, FocusCause::Navigated);
    }
}
fn tint_buttons(
    focus: Res<InputFocus>,
    mut buttons: Query<(Entity, &Hovered, Has<Pressed>, &mut BackgroundColor), With<MenuAction>>,
    mut borders: Query<(Entity, &mut BorderColor), With<WidgetKey>>,
) {
    for (entity, mut border) in &mut borders {
        border.set_if_neq(BorderColor::all(if focus.get() == Some(entity) {
            widgets::WARM
        } else {
            Color::NONE
        }));
    }
    for (entity, hovered, pressed, mut color) in &mut buttons {
        let wanted = if pressed {
            BUTTON_PRESSED
        } else if hovered.get() || focus.get() == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        color.set_if_neq(BackgroundColor(wanted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
