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
    ui::{InteractionDisabled, ScrollPosition},
    ui_widgets::{Activate, Button, ScrollArea, TextInput},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::{
    balancing::Balancing,
    input::InputMode,
    menu::{
        options::{self, Setting},
        theme::{self, ButtonStyle, Entrance, StyledField, TypeRole},
        widgets::{self, ResponsiveGroup, ShellPanel, UiSignal, UiSignals, WidgetKey},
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
                    update_availability,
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

#[derive(Resource, Default)]
struct MenuState {
    modal: Modal,
    focus_target: Option<String>,
    save_preview: Option<String>,
    save_problem: Option<String>,
    options_before: Option<Preferences>,
    preview_at: Option<f64>,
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

fn allowed_action(modal: Modal, action: MenuAction) -> bool {
    match modal {
        Modal::None => !matches!(
            action,
            MenuAction::Change(..)
                | MenuAction::Preview(..)
                | MenuAction::SaveNow
                | MenuAction::LeaveNow
                | MenuAction::Back
                | MenuAction::ApplyOptions
        ),
        Modal::Settings => matches!(
            action,
            MenuAction::Change(..)
                | MenuAction::Preview(..)
                | MenuAction::Back
                | MenuAction::ApplyOptions
        ),
        Modal::ConfirmSave => matches!(action, MenuAction::SaveNow | MenuAction::Back),
        Modal::ConfirmLeave => matches!(action, MenuAction::LeaveNow | MenuAction::Back),
    }
}
fn on_activate(
    event: On<Activate>,
    buttons: Query<&MenuAction, Without<InteractionDisabled>>,
    mut state: ResMut<MenuState>,
    mut signals: ResMut<UiSignals>,
) {
    if let Ok(action) = buttons.get(event.entity)
        && allowed_action(state.modal, *action)
    {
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
    time: Res<Time<Real>>,
    mut audio: Option<ResMut<crate::audio::mixer::AudioRequests>>,
) {
    if state.commands.is_empty() {
        return;
    }
    for action in std::mem::take(&mut state.commands) {
        if !allowed_action(state.modal, action) {
            continue;
        }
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
            MenuAction::Preview(setting) => {
                let now = time.elapsed_secs_f64();
                if state.preview_at.is_none_or(|old| now - old > 0.35)
                    && let (Some((path, bus)), Some(audio)) =
                        (setting.preview(), audio.as_deref_mut())
                {
                    state.preview_at = Some(now);
                    audio.one_shot(path, bus, None, 0.7, 1.);
                }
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
    widget_keys: Query<(Option<&Field>, &WidgetKey)>,
    roots: Query<Entity, With<MenuRoot>>,
    scrolls: Query<&ScrollPosition, With<ShellPanel>>,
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
    let animate = match (shown.as_ref(), view.as_ref()) {
        (Some(old), Some(next)) => old.modal != next.modal || old.main != next.main,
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
            .filter(|key| key.0.starts_with("menu:") || key.0.starts_with("field:"))
            .map(|key| key.0.clone());
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(view) = view else {
        return;
    };
    let preferred = if view.modal != Modal::None {
        MenuAction::Back
    } else if view.main && view.status == NetStatus::Connecting {
        MenuAction::Leave
    } else if view.main && view.save_preview.is_some() {
        MenuAction::LoadSolo
    } else if view.main {
        MenuAction::Solo
    } else {
        MenuAction::Resume
    };
    if state.focus_target.is_none() {
        state.focus_target = Some(action_key(preferred));
    }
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
                scroll,
                theme::surface_node(),
                BoxShadow::new(
                    Color::srgba(0., 0., 0., 0.4),
                    px(0.),
                    px(8.),
                    px(1.),
                    px(32.),
                ),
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
                Modal::None if view.main => main_menu(panel, &view, &inputs, focused, animate),
                Modal::None => pause_menu(panel, &view),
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
    stage(
        panel,
        Node {
            width: percent(100.),
            flex_direction: FlexDirection::Column,
            row_gap: px(3.),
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
            // Four cold telemetry bars and one warm action rail, no downloaded art.
            hero.spawn((
                Node {
                    column_gap: px(4.),
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|line| {
                for i in 0..4 {
                    line.spawn((
                        Node {
                            width: px(18.),
                            height: px(4.),
                            ..default()
                        },
                        BackgroundColor(if i == 0 { theme::WARM } else { theme::ICE }),
                        Pickable::IGNORE,
                    ));
                }
                theme::label(line, "  STATION / MISSIONSLEITUNG", TypeRole::Overline);
            });
            theme::label(hero, "EISPLANET", TypeRole::Display);
            theme::label(hero, "Aufbrechen. Auftauen. Zusammen.", TypeRole::Body);
        },
    );
    // The title rail remains on the screen even while waiting for the host.
    if view.status == NetStatus::Connecting {
        theme::status(
            panel,
            "VERBINDUNG",
            "Der Host wird gesucht. Du kannst abbrechen und deine Eingabe behalten.",
            false,
        );
        row(panel, |row| button(row, "Abbrechen", MenuAction::Leave));
        return;
    }
    if let NetStatus::Lost(cause) = &view.status {
        theme::status(panel, "VERBINDUNG FEHLGESCHLAGEN", cause.clone(), true);
        if view.can_retry {
            row(panel, |row| {
                button(row, "Erneut verbinden", MenuAction::Retry)
            });
        }
    }
    notice(panel, view);

    stage(
        panel,
        Node {
            width: percent(100.),
            flex_direction: FlexDirection::Column,
            row_gap: px(8.),
            ..default()
        },
        animate,
        1,
        |group| {
            group.spawn(theme::section_node()).with_children(|card| {
                theme::label(card, "01  /  EINSATZ", TypeRole::Overline);
                let can_load = view.save_preview.is_some();
                if let Some(summary) = &view.save_preview {
                    theme::label(card, summary.clone(), TypeRole::Metric);
                } else {
                    theme::label(
                        card,
                        "Eine neue Mission auf dem Eisplaneten beginnen.",
                        TypeRole::Body,
                    );
                }
                row(card, |row| {
                    if can_load {
                        button_with_style(
                            row,
                            "Spielstand fortsetzen",
                            MenuAction::LoadSolo,
                            ButtonStyle::Primary,
                        );
                        button_with_style(
                            row,
                            "Neue Solo-Runde",
                            MenuAction::Solo,
                            ButtonStyle::Secondary,
                        );
                    } else {
                        button_with_style(
                            row,
                            "Solo spielen",
                            MenuAction::Solo,
                            ButtonStyle::Primary,
                        );
                    }
                    button(row, "Einstellungen", MenuAction::Options);
                    button(row, "Beenden", MenuAction::Quit);
                });
                if let Some(problem) = &view.save_problem {
                    theme::status(card, "SPIELSTAND NICHT LADBAR", problem.clone(), true);
                }
            });
        },
    );
    let mut grid = panel.spawn((ResponsiveGroup::default(), ResponsiveGroup::node()));
    if animate {
        grid.insert(Entrance::new(2));
    }
    grid.with_children(|grid| {
        grid.spawn(theme::section_node()).with_children(|card| {
            theme::label(card, "02  /  KOOP · HOST", TypeRole::Overline);
            theme::label(card, "Gemeinsam starten", TypeRole::Heading);
            theme::label(
                card,
                "Du bestimmst die Runde. Die Einladung steht danach im Spiel unter Esc.",
                TypeRole::Caption,
            );
            field(card, "Lokaler Port", Field::Port, inputs, focused);
            row(card, |row| {
                button(row, "Runde hosten", MenuAction::Host);
                if view.save_preview.is_some() {
                    button(row, "Spielstand hosten", MenuAction::LoadHost);
                }
            });
            theme::label(
                card,
                "0 wählt automatisch einen freien Port.",
                TypeRole::Caption,
            );
        });
        grid.spawn(theme::section_node()).with_children(|card| {
            theme::label(card, "03  /  KOOP · GAST", TypeRole::Overline);
            theme::label(card, "Einladung einlösen", TypeRole::Heading);
            field(card, "Adresse", Field::Address, inputs, focused);
            field(card, "Code", Field::Code, inputs, focused);
            row(card, |row| button(row, "Beitreten", MenuAction::Join));
            theme::label(card, JOIN_HELP, TypeRole::Caption);
        });
    });
    stage(
        panel,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(5.),
            ..default()
        },
        animate,
        3,
        |foot| {
            theme::label(
                foot,
                "TAB  NÄCHSTES FELD     ENTER  BESTÄTIGEN     ESC  ZURÜCK",
                TypeRole::Overline,
            );
            theme::label(foot, TUNNEL_HELP, TypeRole::Caption);
        },
    );
}

fn pause_menu(panel: &mut ChildSpawnerCommands, view: &View) {
    theme::label(panel, "STATION / SPIELPAUSE", TypeRole::Overline);
    theme::label(panel, "Pause", TypeRole::Display);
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
        button_with_style(row, "Weiter", MenuAction::Resume, ButtonStyle::Primary);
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
    theme::label(panel, "SICHERHEITSABFRAGE", TypeRole::Overline);
    theme::label(panel, title, TypeRole::Display);
    theme::status(panel, "BITTE BESTÄTIGEN", text, true);
    row(panel, |row| {
        button(row, "Abbrechen", MenuAction::Back);
        button_with_style(row, "Bestätigen", action, ButtonStyle::Danger);
    });
}
fn settings_menu(panel: &mut ChildSpawnerCommands, view: &View) {
    theme::label(panel, "STATION / LOKALE OPTIONEN", TypeRole::Overline);
    theme::label(panel, "Einstellungen", TypeRole::Display);
    label(
        panel,
        "Nur auf diesem Rechner. Lautstärke-Vorschau sofort. Abbrechen stellt die alten Werte wieder her.",
        14.,
        DIM,
    );
    for (heading, settings) in [
        ("01 / TON", &options::SETTINGS[..6]),
        ("02 / STEUERUNG UND SICHT", &options::SETTINGS[6..9]),
        ("03 / BARRIEREARM SPIELEN", &options::SETTINGS[9..]),
    ] {
        theme::label(panel, heading, TypeRole::Overline);
        panel
            .spawn((ResponsiveGroup::default(), ResponsiveGroup::node()))
            .with_children(|grid| {
                for (setting, title) in settings {
                    grid.spawn(theme::section_node()).with_children(|item| {
                        theme::label(item, *title, TypeRole::Body);
                        if let Some(volume) = setting.volume(&view.prefs) {
                            item.spawn((
                                Node {
                                    width: percent(100.),
                                    height: px(5.),
                                    ..default()
                                },
                                BackgroundColor(theme::LINE),
                                Pickable::IGNORE,
                            ))
                            .with_child((
                                Node {
                                    width: percent(volume * 100.),
                                    height: percent(100.),
                                    ..default()
                                },
                                BackgroundColor(theme::ICE),
                                Pickable::IGNORE,
                            ));
                        }
                        row(item, |row| {
                            theme::label(row, setting.value(&view.prefs), TypeRole::Metric);
                            if setting.toggle() {
                                let enabled = match setting {
                                    Setting::Motion => view.prefs.reduced_motion,
                                    Setting::Hints => view.prefs.hints,
                                    _ => false,
                                };
                                button_with_style(
                                    row,
                                    if enabled {
                                        "Ausschalten"
                                    } else {
                                        "Einschalten"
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
                                    "Anhören  >",
                                    MenuAction::Preview(*setting),
                                    ButtonStyle::Quiet,
                                );
                            }
                        });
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
        let success = text == "Kopiert."
            || text == "Einstellungen gespeichert."
            || text.starts_with("Spielstand gespeichert:");
        theme::status(
            panel,
            if success {
                "BESTÄTIGT"
            } else {
                "HINWEIS / EINGABE PRÜFEN"
            },
            text.clone(),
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
    if let Some(target) = state.focus_target.take() {
        let desired = keys
            .iter()
            .find(|(_, key)| key.0 == target)
            .map(|(e, _)| e)
            .or_else(|| {
                [
                    MenuAction::Back,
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
    mut fields: Query<(&Field, &mut StyledField)>,
) {
    for (field, mut style) in &mut fields {
        style.invalid = *field == Field::Port && inputs.port().is_err();
    }
    for (entity, action, disabled) in &buttons {
        let unavailable = match action {
            MenuAction::Join => inputs.join().is_err(),
            MenuAction::Host | MenuAction::LoadHost => inputs.port().is_err(),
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

#[cfg(test)]
mod tests {
    use super::*;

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
