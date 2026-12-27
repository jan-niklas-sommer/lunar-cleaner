//! E121: one local controller frame. Never emits keyboard/mouse events,
//! purchases, or world mutations. Existing gameplay producers merge these
//! actions with their keyboard/mouse inputs and remain the sole Outbox owners.
use super::{CameraMode, InputMode};
use crate::{
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, SnapshotEpoch, types::VehicleId},
    supply::placement::BuildMode,
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::{
    input::{
        InputSystems,
        gamepad::GamepadConnectionEvent,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    },
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{NavAction, TabNavigation, TabNavigationError},
    },
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The only action contexts that may be active at any instant. Separate
/// contexts permit safe reuse of South for jump, build, menu, map or work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControllerContext {
    #[default]
    Inactive,
    Menu,
    Shop,
    Map,
    Photo,
    Walk,
    Build,
    OffRoad,
    WorkTruck,
    Hovercraft,
    Plane,
    Ship,
    DeveloperFly,
}
impl ControllerContext {
    const fn mask(self) -> u64 {
        1 << (self as u8)
    }
    fn vehicle(kind: VehicleKind) -> Self {
        match kind {
            VehicleKind::GKlasse => Self::OffRoad,
            VehicleKind::Unimog => Self::WorkTruck,
            VehicleKind::Hovercraft => Self::Hovercraft,
            VehicleKind::Cessna => Self::Plane,
            VehicleKind::Raumschiff => Self::Ship,
        }
    }
    fn is_menu(self) -> bool {
        matches!(self, Self::Menu | Self::Shop)
    }
}
pub const DEFAULT_DEADZONE: f32 = 0.18;
const WALK: u64 = ControllerContext::Walk.mask();
const BUILD: u64 = ControllerContext::Build.mask();
const ROAD: u64 = ControllerContext::OffRoad.mask();
const TRUCK: u64 = ControllerContext::WorkTruck.mask();
const HOVER: u64 = ControllerContext::Hovercraft.mask();
const PLANE: u64 = ControllerContext::Plane.mask();
const SHIP: u64 = ControllerContext::Ship.mask();
const MAP: u64 = ControllerContext::Map.mask();
const PHOTO: u64 = ControllerContext::Photo.mask();
const DEV: u64 = ControllerContext::DeveloperFly.mask();
const MENUS: u64 = ControllerContext::Menu.mask() | ControllerContext::Shop.mask();
const PLAY: u64 = WALK | BUILD | ROAD | TRUCK | HOVER | PLANE | SHIP;
const VEHICLES: u64 = ROAD | TRUCK | HOVER | PLANE | SHIP;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PadControl {
    South,
    East,
    North,
    West,
    Lb,
    Lt,
    Rb,
    Rt,
    Select,
    Start,
    Ls,
    Rs,
    Up,
    Down,
    Left,
    Right,
}
impl PadControl {
    pub const ALL: [Self; 16] = [
        Self::South,
        Self::East,
        Self::North,
        Self::West,
        Self::Lb,
        Self::Lt,
        Self::Rb,
        Self::Rt,
        Self::Select,
        Self::Start,
        Self::Ls,
        Self::Rs,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
    ];
    pub fn button(self) -> GamepadButton {
        match self {
            Self::South => GamepadButton::South,
            Self::East => GamepadButton::East,
            Self::North => GamepadButton::North,
            Self::West => GamepadButton::West,
            Self::Lb => GamepadButton::LeftTrigger,
            Self::Lt => GamepadButton::LeftTrigger2,
            Self::Rb => GamepadButton::RightTrigger,
            Self::Rt => GamepadButton::RightTrigger2,
            Self::Select => GamepadButton::Select,
            Self::Start => GamepadButton::Start,
            Self::Ls => GamepadButton::LeftThumb,
            Self::Rs => GamepadButton::RightThumb,
            Self::Up => GamepadButton::DPadUp,
            Self::Down => GamepadButton::DPadDown,
            Self::Left => GamepadButton::DPadLeft,
            Self::Right => GamepadButton::DPadRight,
        }
    }
    pub const fn code(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::East => "east",
            Self::North => "north",
            Self::West => "west",
            Self::Lb => "lb",
            Self::Lt => "lt",
            Self::Rb => "rb",
            Self::Rt => "rt",
            Self::Select => "select",
            Self::Start => "start",
            Self::Ls => "ls",
            Self::Rs => "rs",
            Self::Up => "dpad_up",
            Self::Down => "dpad_down",
            Self::Left => "dpad_left",
            Self::Right => "dpad_right",
        }
    }
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.code() == code)
    }
    fn mask(self) -> u32 {
        1 << (self as u8)
    }
    pub fn symbol(self, style: PadStyle) -> &'static str {
        use PadControl::*;
        match (self, style) {
            (South, PadStyle::PlayStation) => "×",
            (East, PadStyle::PlayStation) => "○",
            (North, PadStyle::PlayStation) => "△",
            (West, PadStyle::PlayStation) => "□",
            (Lb, PadStyle::PlayStation) => "L1",
            (Rb, PadStyle::PlayStation) => "R1",
            (Lt, PadStyle::PlayStation) => "L2",
            (Rt, PadStyle::PlayStation) => "R2",
            (South, PadStyle::Nintendo) => "B",
            (East, PadStyle::Nintendo) => "A",
            (North, PadStyle::Nintendo) => "X",
            (West, PadStyle::Nintendo) => "Y",
            (Lb, PadStyle::Nintendo) => "L",
            (Rb, PadStyle::Nintendo) => "R",
            (Lt, PadStyle::Nintendo) => "ZL",
            (Rt, PadStyle::Nintendo) => "ZR",
            (South, _) => "A",
            (East, _) => "B",
            (North, _) => "Y",
            (West, _) => "X",
            (Lb, _) => "LB",
            (Rb, _) => "RB",
            (Lt, _) => "LT",
            (Rt, _) => "RT",
            (Select, _) => "View",
            (Start, _) => "Menu",
            (Ls, _) => "L-Stick",
            (Rs, _) => "R-Stick",
            (Up, _) => "D↑",
            (Down, _) => "D↓",
            (Left, _) => "D←",
            (Right, _) => "D→",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadStyle {
    #[default]
    Generic,
    PlayStation,
    Nintendo,
    SteamDeck,
}
impl PadStyle {
    fn from_vendor(vendor: Option<u16>) -> Self {
        match vendor {
            Some(0x054c) => Self::PlayStation,
            Some(0x057e) => Self::Nintendo,
            Some(0x28de) => Self::SteamDeck,
            _ => Self::Generic,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputGlyphs {
    #[default]
    KeyboardMouse,
    Controller(PadStyle),
}

/// Stable semantic IDs, distinct from physical buttons and host action IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ControlAction {
    JumpJetpack,
    Sprint,
    Tool,
    Interact,
    Workbench,
    PreviousTool,
    NextTool,
    Pause,
    OpenMap,
    OpenShop,
    Ping,
    AssignHelper,
    CameraCycle,
    BuildConfirm,
    BuildCancel,
    VehicleWork,
    FlightToggle,
    ClimbUp,
    ClimbDown,
    UiPrevious,
    UiNext,
    UiActivate,
    Back,
    UiValueDown,
    UiValueUp,
    UiPaste,
    PageUp,
    PageDown,
    MapSelect,
    MapPing,
    MapMode,
    MapHome,
    MapPrevious,
    MapNext,
    MapZoomIn,
    MapZoomOut,
    FlyFaster,
    FlySlower,
}
impl ControlAction {
    pub const ALL: [Self; 38] = [
        Self::JumpJetpack,
        Self::Sprint,
        Self::Tool,
        Self::Interact,
        Self::Workbench,
        Self::PreviousTool,
        Self::NextTool,
        Self::Pause,
        Self::OpenMap,
        Self::OpenShop,
        Self::Ping,
        Self::AssignHelper,
        Self::CameraCycle,
        Self::BuildConfirm,
        Self::BuildCancel,
        Self::VehicleWork,
        Self::FlightToggle,
        Self::ClimbUp,
        Self::ClimbDown,
        Self::UiPrevious,
        Self::UiNext,
        Self::UiActivate,
        Self::Back,
        Self::UiValueDown,
        Self::UiValueUp,
        Self::UiPaste,
        Self::PageUp,
        Self::PageDown,
        Self::MapSelect,
        Self::MapPing,
        Self::MapMode,
        Self::MapHome,
        Self::MapPrevious,
        Self::MapNext,
        Self::MapZoomIn,
        Self::MapZoomOut,
        Self::FlyFaster,
        Self::FlySlower,
    ];
    pub fn id(self) -> &'static str {
        use ControlAction::*;
        match self {
            JumpJetpack => "jump_jetpack",
            Sprint => "sprint",
            Tool => "tool",
            Interact => "interact",
            Workbench => "workbench",
            PreviousTool => "previous_tool",
            NextTool => "next_tool",
            Pause => "pause",
            OpenMap => "open_map",
            OpenShop => "open_shop",
            Ping => "ping",
            AssignHelper => "assign_helper",
            CameraCycle => "camera_cycle",
            BuildConfirm => "build_confirm",
            BuildCancel => "build_cancel",
            VehicleWork => "vehicle_work",
            FlightToggle => "flight_toggle",
            ClimbUp => "climb_up",
            ClimbDown => "climb_down",
            UiPrevious => "ui_previous",
            UiNext => "ui_next",
            UiActivate => "ui_activate",
            Back => "back",
            UiValueDown => "ui_value_down",
            UiValueUp => "ui_value_up",
            UiPaste => "ui_paste",
            PageUp => "page_up",
            PageDown => "page_down",
            MapSelect => "map_select",
            MapPing => "map_ping",
            MapMode => "map_mode",
            MapHome => "map_home",
            MapPrevious => "map_previous",
            MapNext => "map_next",
            MapZoomIn => "map_zoom_in",
            MapZoomOut => "map_zoom_out",
            FlyFaster => "fly_faster",
            FlySlower => "fly_slower",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }
    pub const fn scope(self) -> u64 {
        use ControlAction::*;
        match self {
            JumpJetpack | Tool | Workbench | PreviousTool | NextTool => WALK,
            Sprint => WALK | BUILD,
            Interact => WALK | VEHICLES,
            Pause => PLAY | DEV,
            OpenMap | OpenShop | Ping => PLAY,
            AssignHelper => WALK | VEHICLES,
            CameraCycle => VEHICLES,
            BuildConfirm | BuildCancel => BUILD,
            VehicleWork => TRUCK | HOVER | SHIP,
            FlightToggle => SHIP,
            ClimbUp | ClimbDown => PLANE | SHIP | DEV,
            FlyFaster | FlySlower => DEV,
            UiPrevious | UiNext | UiActivate | UiValueDown | UiValueUp | UiPaste | PageUp
            | PageDown => MENUS,
            Back => MENUS | MAP | PHOTO,
            MapSelect | MapPing | MapMode | MapHome | MapPrevious | MapNext | MapZoomIn
            | MapZoomOut => MAP,
        }
    }
    fn default_control(self) -> PadControl {
        use ControlAction::*;
        use PadControl::*;
        match self {
            JumpJetpack | BuildConfirm | VehicleWork | UiActivate | MapSelect => South,
            Tool | ClimbUp | MapZoomIn => Rt,
            Sprint => Ls,
            Interact | UiPaste | MapPing => West,
            Workbench => Left,
            PreviousTool | PageUp | FlySlower => Lb,
            NextTool | PageDown | FlyFaster => Rb,
            Pause => Start,
            OpenMap => Up,
            OpenShop => Right,
            Ping => Down,
            AssignHelper => Select,
            CameraCycle => Rs,
            BuildCancel | Back => East,
            FlightToggle | MapMode => North,
            ClimbDown | MapZoomOut => Lt,
            UiPrevious => Up,
            UiNext => Down,
            UiValueDown | MapPrevious => Left,
            UiValueUp | MapNext => Right,
            MapHome => Select,
        }
    }
    fn mask(self) -> u64 {
        1 << (self as u8)
    }
}
pub type Pair = [Option<PadControl>; 2];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct StoredPair {
    #[serde(skip_serializing_if = "Option::is_none")]
    primary: Option<PadControl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    secondary: Option<PadControl>,
}
impl From<Pair> for StoredPair {
    fn from(pair: Pair) -> Self {
        Self {
            primary: pair[0],
            secondary: pair[1],
        }
    }
}
impl From<StoredPair> for Pair {
    fn from(p: StoredPair) -> Self {
        [p.primary, p.secondary]
    }
}

/// The host can serialize this *within its existing local Preferences*.
/// Defaults are valid on old profiles. No second config file or replica.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamepadConfig {
    pub deadzone: f32,
    pub look_sensitivity: f32,
    pub revision: u64,
    bindings: BTreeMap<ControlAction, StoredPair>,
}
impl Default for GamepadConfig {
    fn default() -> Self {
        Self {
            deadzone: DEFAULT_DEADZONE,
            look_sensitivity: 1.0,
            revision: 0,
            bindings: ControlAction::ALL
                .into_iter()
                .map(|a| (a, [Some(a.default_control()), None].into()))
                .collect(),
        }
    }
}
/// E181's actual transaction for a captured native controller button. An
/// unavailable swap is shown to the player but can never alter configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingOffer {
    pub action: ControlAction,
    pub alternative: crate::studio::bindings::model::Alternative,
    pub button: PadControl,
    pub conflicts: Vec<(ControlAction, crate::studio::bindings::model::Alternative)>,
    pub proposal: Option<crate::studio::bindings::model::Proposal>,
}
impl GamepadConfig {
    /// Supply the E181 editor with actual IDs, scopes, defaults and current
    /// bindings; there are no fake keyboard assignments in this controller view.
    fn binding_editor(&self) -> Result<crate::studio::bindings::model::BindingEditor, String> {
        use crate::studio::bindings::model::{
            ActionSpec, BindingEditor, Device, Scope, SuppliedAction, Token,
        };
        let encode = |pair: Pair| {
            [
                pair[0].map(|p| Token::new(Device::Controller, p.code())),
                pair[1].map(|p| Token::new(Device::Controller, p.code())),
            ]
        };
        let defaults = Self::default();
        let rows = ControlAction::ALL
            .into_iter()
            .map(|action| SuppliedAction {
                spec: ActionSpec {
                    id: action.id().into(),
                    group_key: "controller".into(),
                    label_key: action.id().into(),
                    scope: Scope(action.scope()),
                    required: [false, true],
                    defaults: [[None, None], encode(defaults.binding(action))],
                },
                assigned: [[None, None], encode(self.binding(action))],
            })
            .collect();
        let mut editor =
            BindingEditor::from_snapshot(self.revision, rows).map_err(|e| format!("{e:?}"))?;
        editor.switch_device(Device::Controller);
        Ok(editor)
    }
    pub fn offer_native_button(
        &self,
        action: ControlAction,
        alternative: crate::studio::bindings::model::Alternative,
        button: PadControl,
    ) -> Result<BindingOffer, String> {
        use crate::studio::bindings::model::{CaptureResult, Device, Slot, Token};
        let mut editor = self.binding_editor()?;
        editor
            .begin_capture(Slot::new(action.id(), Device::Controller, alternative))
            .map_err(|e| format!("{e:?}"))?;
        let result = editor
            .offer(Token::new(Device::Controller, button.code()))
            .map_err(|e| format!("{e:?}"))?;
        let mut conflicts = Vec::new();
        let proposal = match result {
            CaptureResult::Conflict(conflict) => {
                conflicts = conflict
                    .others
                    .iter()
                    .filter_map(|s| Some((ControlAction::from_id(&s.action)?, s.alternative)))
                    .collect();
                if conflict.can_swap {
                    editor.swap().map_err(|e| format!("{e:?}"))?;
                    Some(editor.propose().map_err(|e| format!("{e:?}"))?)
                } else {
                    None
                }
            }
            CaptureResult::Applied | CaptureResult::NoChange => {
                Some(editor.propose().map_err(|e| format!("{e:?}"))?)
            }
        };
        // The adapter remains the last authority even if a future E181 model
        // changes its overlap rules. Do not offer an invalid confirmation.
        let proposal = proposal.filter(|p| self.clone().apply_controller_proposal(p).is_ok());
        Ok(BindingOffer {
            action,
            alternative,
            button,
            conflicts,
            proposal,
        })
    }
    pub fn clear_native_slot(
        &mut self,
        action: ControlAction,
        alternative: crate::studio::bindings::model::Alternative,
    ) -> Result<(), String> {
        use crate::studio::bindings::model::{Device, Slot};
        let mut editor = self.binding_editor()?;
        editor
            .clear(&Slot::new(action.id(), Device::Controller, alternative))
            .map_err(|e| format!("{e:?}"))?;
        self.apply_controller_proposal(&editor.propose().map_err(|e| format!("{e:?}"))?)
    }
    pub fn reset_native_buttons(&mut self) -> Result<(), String> {
        let mut editor = self.binding_editor()?;
        editor.reset_device().map_err(|e| format!("{e:?}"))?;
        self.apply_controller_proposal(&editor.propose().map_err(|e| format!("{e:?}"))?)
    }
    pub fn add_developer_defaults(&mut self) {
        for action in [ControlAction::FlyFaster, ControlAction::FlySlower] {
            self.bindings
                .entry(action)
                .or_insert_with(|| [Some(action.default_control()), None].into());
        }
    }
    pub fn binding(&self, action: ControlAction) -> Pair {
        self.bindings
            .get(&action)
            .copied()
            .map(Pair::from)
            .unwrap_or_else(|| {
                if matches!(action, ControlAction::FlySlower | ControlAction::FlyFaster) {
                    [Some(action.default_control()), None]
                } else {
                    [None, None]
                }
            })
    }
    pub fn validate(&self) -> Result<(), String> {
        if !self.deadzone.is_finite() || !(0.0..=0.45).contains(&self.deadzone) {
            return Err("deadzone outside 0..=0.45".into());
        }
        if !self.look_sensitivity.is_finite() || !(0.2..=3.0).contains(&self.look_sensitivity) {
            return Err("look_sensitivity outside 0.2..=3.0".into());
        }
        let mut occupied: BTreeMap<PadControl, u64> = BTreeMap::new();
        for action in ControlAction::ALL {
            let pair = self.binding(action);
            if pair == [None, None] {
                return Err(format!(
                    "missing required controller binding: {}",
                    action.id()
                ));
            }
            for button in pair.into_iter().flatten() {
                let scopes = occupied.entry(button).or_default();
                if *scopes & action.scope() != 0 {
                    return Err(format!(
                        "controller scope conflict: {} / {}",
                        action.id(),
                        button.code()
                    ));
                }
                *scopes |= action.scope();
            }
        }
        Ok(())
    }
    /// Atomic context-checked edit transaction. Use one batch for a swap.
    /// No change survives a stale version, invalid required field or collision.
    pub fn rebind(
        &mut self,
        expected_revision: u64,
        changes: &[(ControlAction, Pair)],
    ) -> Result<(), String> {
        if self.revision != expected_revision {
            return Err("stale controller binding revision".into());
        }
        let mut next = self.clone();
        let mut touched = BTreeSet::new();
        for &(action, pair) in changes {
            if !touched.insert(action) {
                return Err("duplicate binding edit".into());
            }
            next.bindings.insert(action, pair.into());
        }
        next.validate()?;
        if next.bindings != self.bindings {
            next.revision = next
                .revision
                .checked_add(1)
                .ok_or("controller revision exhausted")?;
            *self = next;
        }
        Ok(())
    }
    pub fn symbol(&self, action: ControlAction, style: PadStyle) -> Option<&'static str> {
        self.binding(action)
            .into_iter()
            .flatten()
            .next()
            .map(|p| p.symbol(style))
    }
    /// Translate an E181 proposal from stable IDs and exact previous tokens,
    /// never from translated labels. The existing settings owner persists only
    /// after this succeeds. Keyboard changes require its separate validator.
    pub fn apply_controller_proposal(
        &mut self,
        proposal: &crate::studio::bindings::model::Proposal,
    ) -> Result<(), String> {
        use crate::studio::bindings::model::Device;
        if proposal.based_on_revision != self.revision {
            return Err("stale binding proposal".into());
        }
        let mut pending: BTreeMap<ControlAction, Pair> = BTreeMap::new();
        let mut touched = BTreeSet::new();
        for ch in &proposal.changes {
            if ch.slot.device != Device::Controller {
                return Err("controller proposal contains another device".into());
            }
            let action =
                ControlAction::from_id(&ch.slot.action).ok_or("unknown controller action")?;
            let slot = ch.slot.alternative.index();
            if !touched.insert((action, slot)) {
                return Err("duplicate controller slot".into());
            }
            let decode=|token:&Option<crate::studio::bindings::model::Token>|->Result<Option<PadControl>,String>{
                match token {None=>Ok(None),Some(t) if t.device==Device::Controller=>PadControl::from_code(&t.code).map(Some).ok_or("unknown pad token".into()),_=>Err("wrong device token".into())}
            };
            let pair = pending
                .entry(action)
                .or_insert_with(|| self.binding(action));
            if pair[slot] != decode(&ch.from)? {
                return Err("stale controller slot".into());
            }
            pair[slot] = decode(&ch.to)?;
        }
        self.rebind(
            proposal.based_on_revision,
            &pending.into_iter().collect::<Vec<_>>(),
        )
    }
}

/// Exactly one snapshot per update. It is a read-only input contribution to
/// the existing producer: bool OR for the same action, keyboard axes first.
#[derive(Resource, Clone, Debug, Default)]
pub struct ControllerFrame {
    /// A single fresh raw physical button for the E181 capture UI; no translated identity.
    pub candidate: Option<PadControl>,
    pub device: Option<Entity>,
    pub seat: Option<VehicleId>,
    pub snapshot_epoch: u64,
    pub local_player: Option<crate::session::types::PlayerId>,
    pub context: ControllerContext,
    pub glyphs: InputGlyphs,
    pub pad_style: Option<PadStyle>,
    pub move_axes: Vec2,
    /// Angular deflection; apply time and existing camera rate once.
    pub look_axes: Vec2,
    pub climb: f32,
    pub map_pan: Vec2,
    pub map_zoom: f32,
    pub armed: bool,
    held: u64,
    pressed: u64,
}
impl ControllerFrame {
    /// The fixed simulation can change local ownership/seat/epoch between
    /// PreUpdate sampling and gameplay producers. Revalidate it at consumption.
    pub fn current_for(&self, player: crate::session::types::PlayerId, epoch: u64) -> bool {
        self.armed
            && self.device.is_some()
            && self.local_player == Some(player)
            && self.snapshot_epoch == epoch
    }
    pub fn play_context(&self) -> bool {
        self.armed && self.context.mask() & PLAY != 0
    }
    pub fn walk_context(&self) -> bool {
        self.seat.is_none()
            && matches!(
                self.context,
                ControllerContext::Walk | ControllerContext::Build
            )
    }
    pub fn vehicle_context(&self, id: VehicleId, kind: VehicleKind) -> bool {
        self.seat == Some(id) && self.context == ControllerContext::vehicle(kind)
    }
    pub fn look_pixels(&self, dt: f32, radians_per_pixel: f64) -> Vec2 {
        if !dt.is_finite()
            || dt <= 0.0
            || !radians_per_pixel.is_finite()
            || radians_per_pixel <= 0.0
        {
            return Vec2::ZERO;
        }
        Vec2::new(self.look_axes.x, -self.look_axes.y)
            * (2.0 * dt.min(0.05) / radians_per_pixel as f32)
    }

    pub fn pressed(&self, action: ControlAction) -> bool {
        self.pressed & action.mask() != 0
    }
    pub fn held(&self, action: ControlAction) -> bool {
        self.held & action.mask() != 0
    }
    pub fn choose_move(&self, keyboard: Vec2) -> Vec2 {
        if keyboard != Vec2::ZERO {
            keyboard
        } else {
            self.move_axes
        }
    }
    pub fn ui_symbol(
        &self,
        config: &GamepadConfig,
        action: ControlAction,
        keyboard: &str,
    ) -> String {
        match self.glyphs {
            InputGlyphs::KeyboardMouse => keyboard.to_owned(),
            InputGlyphs::Controller(style) => {
                config.symbol(action, style).unwrap_or(keyboard).to_owned()
            }
        }
    }
}
/// Safe radial stick remap, no NaN or super-unit diagonal.
pub fn radial(raw: Vec2, deadzone: f32) -> Vec2 {
    if !raw.is_finite() || !deadzone.is_finite() || !(0.0..=0.45).contains(&deadzone) {
        return Vec2::ZERO;
    }
    let len = raw.length();
    if !len.is_finite() || len <= deadzone {
        return Vec2::ZERO;
    }
    raw / len * ((len.min(1.0) - deadzone) / (1.0 - deadzone))
}
#[derive(Clone, Copy, Debug, Default)]
struct RawPad {
    held: u32,
    edges: u32,
    left: Vec2,
    right: Vec2,
    analog: [f32; 16],
}
impl RawPad {
    fn from_gamepad(p: &Gamepad) -> Self {
        let mut raw = Self {
            left: p.left_stick(),
            right: p.right_stick(),
            ..default()
        };
        for button in PadControl::ALL {
            let b = button.button();
            if p.pressed(b) {
                raw.held |= button.mask();
            }
            if p.just_pressed(b) {
                raw.edges |= button.mask();
            }
            raw.analog[button as usize] = p
                .get(b)
                .filter(|x| x.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
        }
        raw
    }
    fn neutral(self, deadzone: f32) -> bool {
        self.held == 0
            && self.edges == 0
            && radial(self.left, deadzone) == Vec2::ZERO
            && radial(self.right, deadzone) == Vec2::ZERO
            && self.analog.iter().all(|v| *v <= 0.12)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Gate {
    device: Option<Entity>,
    context: ControllerContext,
    seat: Option<VehicleId>,
    epoch: u64,
    local: Option<crate::session::types::PlayerId>,
    enabled: bool,
    focused: bool,
    capture: bool,
}
#[derive(Resource, Default)]
struct Sampler {
    gate: Gate,
    last_config: Option<GamepadConfig>,
    config_ok: bool,
    armed: bool,
    previous: u32,
    glyphs: InputGlyphs,
}
impl Sampler {
    fn sample(
        &mut self,
        gate: Gate,
        raw: RawPad,
        config: &GamepadConfig,
        style: PadStyle,
        keyboard_mouse: bool,
    ) -> ControllerFrame {
        let config_changed = self.last_config.as_ref() != Some(config);
        if config_changed {
            self.config_ok = config.validate().is_ok();
            self.last_config = Some(config.clone());
        }
        let changed = self.gate != gate || config_changed;
        if changed {
            self.armed = false;
            self.previous = 0;
            self.gate = gate;
        }
        if keyboard_mouse {
            self.glyphs = InputGlyphs::KeyboardMouse;
        }
        let active = gate.device.is_some()
            && gate.enabled
            && gate.focused
            && gate.context != ControllerContext::Inactive
            && self.config_ok;
        if !active {
            self.armed = false;
            self.previous = 0;
            if gate.device.is_none() || keyboard_mouse || !gate.enabled {
                self.glyphs = InputGlyphs::KeyboardMouse;
            }
        }
        let mut frame = ControllerFrame {
            device: gate.device,
            seat: gate.seat,
            snapshot_epoch: gate.epoch,
            local_player: gate.local,
            context: gate.context,
            glyphs: self.glyphs,
            pad_style: gate.device.map(|_| style),
            ..default()
        };
        if !active {
            return frame;
        }
        // Neutral barrier on hot connect, owner swap, focus loss, modal/seat,
        // new snapshot or remapping. Held controls cannot leak into new mode.
        if !self.armed {
            if raw.neutral(config.deadzone) {
                self.armed = true;
            }
            frame.armed = self.armed;
            return frame;
        }
        frame.armed = true;
        let left = radial(raw.left, config.deadzone);
        let right = radial(raw.right, config.deadzone);
        let previous = self.previous;
        let edges = (raw.held & !previous) | raw.edges;
        self.previous = raw.held;
        if keyboard_mouse {
            self.glyphs = InputGlyphs::KeyboardMouse;
        } else if raw.held != 0 || edges != 0 || left != Vec2::ZERO || right != Vec2::ZERO {
            self.glyphs = InputGlyphs::Controller(style);
        }
        frame.glyphs = self.glyphs;
        if !keyboard_mouse && edges.count_ones() == 1 {
            frame.candidate = PadControl::ALL.into_iter().find(|p| edges & p.mask() != 0);
        }
        // Do not emit any regular action when rebinding a button.
        if gate.capture {
            return frame;
        }
        for action in ControlAction::ALL {
            if action.scope() & gate.context.mask() == 0 {
                continue;
            }
            let controls = config.binding(action);
            if controls
                .into_iter()
                .flatten()
                .any(|b| raw.held & b.mask() != 0)
            {
                frame.held |= action.mask();
            }
            if controls
                .into_iter()
                .flatten()
                .any(|b| edges & b.mask() != 0)
            {
                frame.pressed |= action.mask();
            }
        }
        // While navigating a modal, a simultaneous physical keyboard/mouse
        // input wins, including raw Enter/mouse activation from native UI.
        if keyboard_mouse
            && (gate.context.is_menu()
                || matches!(
                    gate.context,
                    ControllerContext::Map | ControllerContext::Photo
                ))
        {
            frame.pressed = 0;
            frame.held = 0;
        }
        let amount = |action: ControlAction| {
            config
                .binding(action)
                .into_iter()
                .flatten()
                .map(|b| {
                    if action.scope() & gate.context.mask() == 0 {
                        0.0
                    } else if matches!(b, PadControl::Rt | PadControl::Lt) {
                        ((raw.analog[b as usize] - 0.12) / 0.88).clamp(0.0, 1.0)
                    } else if raw.held & b.mask() != 0 {
                        1.0
                    } else {
                        0.0
                    }
                })
                .fold(0.0f32, f32::max)
        };
        if gate.context.mask() & (PLAY | DEV) != 0 {
            frame.move_axes = left;
            frame.look_axes = right * config.look_sensitivity;
            frame.climb = amount(ControlAction::ClimbUp) - amount(ControlAction::ClimbDown);
        } else if gate.context == ControllerContext::Map && !keyboard_mouse {
            frame.map_pan = left;
            frame.map_zoom = amount(ControlAction::MapZoomIn) - amount(ControlAction::MapZoomOut);
        }
        // A context change wins over all competing one-shot and held actions
        // in that frame. E.g. Start+RT opens Pause, never one extra heat pulse.
        let exclusive = if gate.context.mask() & (PLAY | DEV) != 0 {
            [
                ControlAction::Pause,
                ControlAction::OpenMap,
                ControlAction::OpenShop,
            ]
            .into_iter()
            .find(|&action| frame.pressed(action))
        } else if matches!(
            gate.context,
            ControllerContext::Map | ControllerContext::Photo
        ) || gate.context.is_menu()
        {
            frame
                .pressed(ControlAction::Back)
                .then_some(ControlAction::Back)
        } else {
            None
        };
        if let Some(action) = exclusive {
            frame.pressed = action.mask();
            frame.held = 0;
            frame.move_axes = Vec2::ZERO;
            frame.look_axes = Vec2::ZERO;
            frame.climb = 0.0;
            frame.map_pan = Vec2::ZERO;
            frame.map_zoom = 0.0;
        }
        frame
    }
}
/// Set only while E181's capture slot is open. Capture suppresses normal
/// controller navigation/gameplay and requires the same neutral barrier.
#[derive(Resource, Default)]
pub struct ControllerCapture(pub bool);
/// Settings keeps its own current pad navigation available until the dialog
/// closes, so toggling the controller Off cannot strand Apply/Cancel.
#[derive(Resource, Default)]
pub struct ControllerSettingsOpen(pub bool);
pub struct ControllerInputPlugin;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControllerInputSet;
impl Plugin for ControllerInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GamepadConfig>()
            .init_resource::<ControllerFrame>()
            .init_resource::<Sampler>()
            .init_resource::<ControllerCapture>()
            .init_resource::<ControllerSettingsOpen>()
            .add_message::<GamepadConnectionEvent>() // also safe in headless fixtures without physical input
            .add_systems(
                PreUpdate,
                (sync_confirmed_preferences, sample_gamepad, navigate_native)
                    .chain()
                    .after(InputSystems)
                    .in_set(ControllerInputSet),
            );
    }
}
/// Only the confirmed Preferences resource is authoritative. Menu edits work
/// on a draft and do not touch the live mapping before successful save/apply.
fn sync_confirmed_preferences(prefs: Option<Res<Preferences>>, mut config: ResMut<GamepadConfig>) {
    if let Some(prefs) = prefs.filter(|p| p.is_changed()) {
        config.set_if_neq(prefs.controller.clone());
    }
}
fn sample_gamepad(
    mut sampler: ResMut<Sampler>,
    mut frame: ResMut<ControllerFrame>,
    config: Res<GamepadConfig>,
    (capture, settings): (Res<ControllerCapture>, Res<ControllerSettingsOpen>),
    (mode, camera, state, prefs, build): (
        Option<Res<InputMode>>,
        Option<Res<CameraMode>>,
        Option<Res<State<GameState>>>,
        Option<Res<Preferences>>,
        Option<Res<BuildMode>>,
    ),
    (players, local, fleet, epoch): (
        Option<Res<Players>>,
        Option<Res<LocalPlayer>>,
        Option<Res<Fleet>>,
        Option<Res<SnapshotEpoch>>,
    ),
    mut connections: MessageReader<GamepadConnectionEvent>,
    pads: Query<(Entity, &Gamepad)>,
    results: Query<(), With<crate::victory::VictoryPanel>>,
    window: Query<&Window, With<PrimaryWindow>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    scroll: Option<Res<AccumulatedMouseScroll>>,
) {
    // The disabled controller may still be explicitly configured via the
    // mouse/keyboard. Capture can read raw input, but cannot emit normal actions.
    let enabled = capture.0
        || (settings.0 && mode.as_deref() == Some(&InputMode::Menu))
        || prefs.as_ref().is_none_or(|p| p.gamepad);
    let focused = window.single().is_ok_and(|w| w.focused);
    // Keep ownership while the selected pad remains present. A newly connected
    // lower Entity cannot steal another controller's held work/jump.
    let pad = if enabled {
        sampler
            .gate
            .device
            .and_then(|id| pads.get(id).ok())
            .or_else(|| pads.iter().min_by_key(|(id, _)| id.to_bits()))
    } else {
        None
    };
    // Same-Entity replug may happen within one event batch; still disarm.
    for event in connections.read() {
        if Some(event.gamepad) == sampler.gate.device {
            sampler.armed = false;
            sampler.previous = 0;
        }
    }
    let seat = local
        .as_ref()
        .and_then(|p| players.as_ref()?.get(p.0)?.vehicle);
    let menu = state.as_ref().is_some_and(|s| *s.get() == GameState::Menu);
    let mode = mode.as_deref().copied().unwrap_or_default();
    let camera = camera.as_deref().copied().unwrap_or_default();
    let context = match mode {
        InputMode::Loading => ControllerContext::Inactive,
        InputMode::Menu => ControllerContext::Menu,
        InputMode::Shop => ControllerContext::Shop,
        InputMode::Map if !results.is_empty() => ControllerContext::Menu,
        InputMode::Map => ControllerContext::Map,
        InputMode::Photo => ControllerContext::Photo,
        InputMode::Play if menu => ControllerContext::Menu,
        InputMode::Play if camera == CameraMode::Fly => ControllerContext::DeveloperFly,
        InputMode::Play if seat.is_some() => seat
            .and_then(|id| fleet.as_ref()?.all.get(&id))
            .map_or(ControllerContext::Inactive, |v| {
                ControllerContext::vehicle(v.kind)
            }),
        InputMode::Play if matches!(camera, CameraMode::Vehicle(_)) => ControllerContext::Inactive,
        InputMode::Play if build.as_deref().is_some_and(|b| *b != BuildMode::Off) => {
            ControllerContext::Build
        }
        InputMode::Play => ControllerContext::Walk,
    };
    let gate = Gate {
        device: pad.map(|(id, _)| id),
        context,
        seat,
        epoch: epoch.as_ref().map_or(0, |e| e.0),
        local: local.as_ref().map(|p| p.0),
        enabled,
        focused,
        capture: capture.0,
    };
    let raw = pad.map_or_else(RawPad::default, |(_, p)| RawPad::from_gamepad(p));
    let style = pad.map_or(PadStyle::Generic, |(_, p)| {
        PadStyle::from_vendor(p.vendor_id())
    });
    let physical = keys
        .as_deref()
        .is_some_and(|k| k.get_just_pressed().next().is_some())
        || mouse
            .as_deref()
            .is_some_and(|m| m.get_just_pressed().next().is_some())
        || motion
            .as_ref()
            .is_some_and(|m| m.delta.length_squared() > 4.0)
        || scroll.as_ref().is_some_and(|s| s.delta != Vec2::ZERO);
    let next = sampler.sample(gate, raw, &config, style, physical);
    *frame = next;
}
fn navigate_native(
    mut commands: Commands,
    frame: Res<ControllerFrame>,
    focus: Option<ResMut<InputFocus>>,
    navigation: TabNavigation,
    disabled: Query<(), With<InteractionDisabled>>,
    buttons: Query<(), (With<Button>, Without<InteractionDisabled>)>,
    visibility: Query<&InheritedVisibility>,
) {
    if !frame.context.is_menu() || !frame.armed {
        return;
    }
    let Some(mut focus) = focus else {
        return;
    };
    let nav = if frame.pressed(ControlAction::UiPrevious) {
        Some(NavAction::Previous)
    } else if frame.pressed(ControlAction::UiNext) {
        Some(NavAction::Next)
    } else {
        None
    };
    if let Some(nav) = nav {
        // Use the real modal/tab ordering. Skip disabled or hidden entries
        // even if an old TabIndex hasn't yet been reconciled.
        let mut probe = focus.clone();
        let mut visited = BTreeSet::new();
        loop {
            let entity = match navigation.navigate(&probe, nav) {
                Ok(entity) => entity,
                Err(TabNavigationError::NoTabGroupForCurrentFocus { new_focus, .. }) => new_focus,
                Err(_) => break,
            };
            if !visited.insert(entity) {
                break;
            }
            if !disabled.contains(entity) && visibility.get(entity).is_ok_and(|v| v.get()) {
                focus.set(entity, FocusCause::Navigated);
                break;
            }
            probe = InputFocus::from_entity(entity);
        }
        return; // move plus confirm cannot activate a different item in one frame
    }
    // Value/tab changes and page scroll must settle before activation. In
    // particular, a simultaneous shop tab edge cannot purchase an old row.
    if frame.pressed(ControlAction::UiValueDown)
        || frame.pressed(ControlAction::UiValueUp)
        || frame.pressed(ControlAction::PageUp)
        || frame.pressed(ControlAction::PageDown)
    {
        return;
    }
    if frame.pressed(ControlAction::UiActivate) {
        if let Some(entity) = focus
            .get()
            .filter(|e| buttons.contains(*e) && visibility.get(*e).is_ok_and(|v| v.get()))
        {
            commands.trigger(Activate { entity });
        }
    }
}

/// Small registered Bevy controller + real game command queue. Tests of the
/// existing producers run directly to avoid graphics, network or save IO.
#[cfg(test)]
pub(crate) mod producer_fixture {
    use super::*;
    use crate::{
        balancing::Balancing,
        session::{
            self, Inbox, NextSeq, Outbox, Role, TickActions, TickHits, TickThaw, ToHost, types::*,
        },
        vehicles::fleet::{Driver, Vehicle},
        world_origin::{MainCamera, WorldOrigin},
    };
    use bevy::{
        ecs::system::RunSystemOnce,
        input::gamepad::{
            GamepadAxis, GamepadConnection, RawGamepadAxisChangedEvent,
            RawGamepadButtonChangedEvent, RawGamepadEvent,
        },
        math::DVec3,
        window::{CursorGrabMode, CursorOptions},
    };
    pub fn app(role: Role) -> App {
        let mut a = App::new();
        a.add_plugins((bevy::input::InputPlugin, crate::input::InputPlugin))
            .insert_resource(role)
            .insert_resource(LocalPlayer(if role == Role::Guest {
                PlayerId::GUEST
            } else {
                PlayerId::HOST
            }))
            .insert_resource(SnapshotEpoch(7))
            .init_resource::<Players>()
            .init_resource::<Outbox>()
            .init_resource::<Inbox>()
            .init_resource::<ToHost>()
            .init_resource::<NextSeq>()
            .init_resource::<TickActions>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<Fleet>()
            .init_resource::<Time<Real>>()
            .insert_resource(Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap())
            .insert_resource(WorldOrigin(DVec3::ZERO));
        let id = a.world().resource::<LocalPlayer>().0;
        a.world_mut().resource_mut::<Players>().join(
            id,
            PlayerPose {
                pos: DVec3::Y * 300.0,
                look: DVec3::NEG_Z,
            },
        );
        a.world_mut().spawn((
            Window {
                focused: true,
                ..default()
            },
            PrimaryWindow,
            CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                ..default()
            },
        ));
        a.world_mut()
            .spawn((MainCamera, Transform::from_xyz(0.0, 301.0, 0.0)));
        a
    }
    pub fn local(app: &App) -> PlayerId {
        app.world().resource::<LocalPlayer>().0
    }
    pub fn connect(app: &mut App) -> Entity {
        let id = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(GamepadConnectionEvent::new(
            id,
            GamepadConnection::Connected {
                name: "E121 fixture".into(),
                vendor_id: None,
                product_id: None,
            },
        ));
        app.update();
        app.update();
        id
    }
    pub fn disconnect(app: &mut App, id: Entity) {
        app.world_mut().write_message(GamepadConnectionEvent::new(
            id,
            GamepadConnection::Disconnected,
        ));
        app.update();
        app.update();
    }
    pub fn button(app: &mut App, id: Entity, button: PadControl, value: f32) {
        app.world_mut()
            .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                id,
                button.button(),
                value,
            )));
        app.update();
    }
    pub fn axis(app: &mut App, id: Entity, axis: GamepadAxis, value: f32) {
        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                id, axis, value,
            )));
        app.update();
    }
    pub fn actions(app: &mut App) -> Vec<ActionKind> {
        let w = app.world_mut();
        w.run_system_once(session::begin_tick).unwrap();
        if *w.resource::<Role>() == Role::Guest {
            std::mem::take(&mut w.resource_mut::<ToHost>().0)
                .into_iter()
                .map(|a| a.kind)
                .collect()
        } else {
            w.resource::<TickActions>()
                .0
                .iter()
                .map(|a| a.kind.clone())
                .collect()
        }
    }
    pub fn vehicle(app: &mut App, id: VehicleId, kind: VehicleKind, seated: bool) {
        let player = local(app);
        let mut w = app.world_mut();
        w.resource_mut::<Fleet>().all.insert(
            id,
            Vehicle {
                id,
                kind,
                pos: DVec3::Y * 300.0,
                last_pos: DVec3::Y * 300.0,
                forward: DVec3::NEG_Z,
                speed: 0.0,
                breite_stufe: 0,
                tempo_stufe: 0,
                driver: seated.then_some(Driver::Player(player)),
                intent: DriveIntent::default(),
                energy: 1.0,
                working: false,
                flying: false,
            },
        );
        w.resource_mut::<Players>().get_mut(player).unwrap().vehicle = seated.then_some(id);
        w.insert_resource(if seated {
            CameraMode::Vehicle(id)
        } else {
            CameraMode::Walk
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::gamepad::{
        GamepadConnection, RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent,
        RawGamepadEvent,
    };
    use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};

    #[test]
    fn scoped_bindings_and_atomic_swap_reject_conflicts_and_stale_revisions() {
        let mut cfg = GamepadConfig::default();
        cfg.validate().unwrap();
        let original = cfg.clone();
        let north = [Some(PadControl::North), None];
        let south = [Some(PadControl::South), None];
        // Ship work and flight coexist; cannot share one control.
        assert!(
            cfg.rebind(0, &[(ControlAction::VehicleWork, north)])
                .is_err()
        );
        assert_eq!(cfg, original);
        cfg.rebind(
            0,
            &[
                (ControlAction::VehicleWork, north),
                (ControlAction::FlightToggle, south),
            ],
        )
        .unwrap();
        assert_eq!(cfg.revision, 1);
        assert!(
            cfg.rebind(0, &[(ControlAction::VehicleWork, south)])
                .is_err()
        );
        assert!(
            cfg.rebind(1, &[(ControlAction::Tool, [None, None])])
                .is_err()
        );
        assert_eq!(cfg.binding(ControlAction::JumpJetpack), south);
        assert_eq!(cfg.binding(ControlAction::BuildConfirm), south);
        assert_eq!(cfg.binding(ControlAction::UiActivate), south);
        let wire = toml::to_string(&cfg).unwrap();
        assert_eq!(toml::from_str::<GamepadConfig>(&wire).unwrap(), cfg);
        let mut invalid = cfg.clone();
        invalid.deadzone = f32::NAN;
        assert!(invalid.validate().is_err());
        assert!((radial(Vec2::splat(1.0), 0.18).length() - 1.0).abs() < 1e-6);
        assert_eq!(radial(Vec2::new(f32::NAN, 0.2), 0.18), Vec2::ZERO);
    }

    fn gate(context: ControllerContext, id: Entity) -> Gate {
        Gate {
            device: Some(id),
            context,
            enabled: true,
            focused: true,
            ..default()
        }
    }
    fn raw(controls: &[PadControl]) -> RawPad {
        RawPad {
            held: controls.iter().fold(0, |mask, c| mask | c.mask()),
            ..default()
        }
    }
    #[test]
    fn capture_and_confirmed_proposal_are_single_atomic_gui_transactions() {
        use crate::studio::bindings::model::{Alternative, Change, Device, Proposal, Slot, Token};
        let mut cfg = GamepadConfig::default();
        let token = |p: PadControl| Some(Token::new(Device::Controller, p.code()));
        let mut proposal = Proposal {
            based_on_revision: 0,
            changes: vec![
                Change {
                    slot: Slot::new(
                        ControlAction::VehicleWork.id(),
                        Device::Controller,
                        Alternative::Primary,
                    ),
                    from: token(PadControl::South),
                    to: token(PadControl::North),
                },
                Change {
                    slot: Slot::new(
                        ControlAction::FlightToggle.id(),
                        Device::Controller,
                        Alternative::Primary,
                    ),
                    from: token(PadControl::North),
                    to: token(PadControl::South),
                },
            ],
        };
        cfg.apply_controller_proposal(&proposal).unwrap();
        assert_eq!(cfg.revision, 1);
        assert!(cfg.apply_controller_proposal(&proposal).is_err());
        proposal.based_on_revision = 1; // Even matching revision, old slot values do not match.
        assert!(cfg.apply_controller_proposal(&proposal).is_err());
        let mut w = World::new();
        let id = w.spawn_empty().id();
        let mut sampler = Sampler::default();
        let mut g = gate(ControllerContext::Menu, id);
        g.capture = true;
        sampler.sample(g, RawPad::default(), &cfg, PadStyle::Generic, false);
        let frame = sampler.sample(g, raw(&[PadControl::South]), &cfg, PadStyle::Generic, false);
        assert_eq!(frame.candidate, Some(PadControl::South));
        assert!(!frame.pressed(ControlAction::UiActivate));
        g.capture = false;
        assert!(
            !sampler
                .sample(g, raw(&[PadControl::South]), &cfg, PadStyle::Generic, false)
                .pressed(ControlAction::UiActivate)
        );
        let walk = gate(ControllerContext::Walk, id);
        sampler.sample(walk, RawPad::default(), &cfg, PadStyle::Generic, false);
        let frame = sampler.sample(
            walk,
            raw(&[PadControl::Start, PadControl::South]),
            &cfg,
            PadStyle::Generic,
            false,
        );
        assert!(frame.pressed(ControlAction::Pause) && !frame.pressed(ControlAction::JumpJetpack));
    }

    #[test]
    fn every_vehicle_context_and_neutral_barriers_are_exact() {
        let config = GamepadConfig::default();
        let mut w = World::new();
        let a = w.spawn_empty().id();
        let b = w.spawn_empty().id();
        let mut sampler = Sampler::default();
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Hovercraft,
            VehicleKind::Cessna,
            VehicleKind::Raumschiff,
        ] {
            let context = ControllerContext::vehicle(kind);
            let mut gate = gate(context, a);
            let down = RawPad {
                left: Vec2::splat(1.0),
                ..raw(&[PadControl::South, PadControl::North])
            };
            // Changed owner/context cannot replay held flight or work.
            assert!(
                !sampler
                    .sample(gate, down, &config, PadStyle::Generic, false)
                    .armed
            );
            sampler.sample(gate, RawPad::default(), &config, PadStyle::Generic, false);
            let f = sampler.sample(gate, down, &config, PadStyle::Generic, false);
            assert!(f.armed && f.move_axes.length() > 0.99);
            assert_eq!(f.pressed(ControlAction::VehicleWork), kind.is_worker());
            assert_eq!(
                f.pressed(ControlAction::FlightToggle),
                kind == VehicleKind::Raumschiff
            );
            assert!(!f.held(ControlAction::JumpJetpack) && !f.held(ControlAction::Tool));
            assert!(
                !sampler
                    .sample(gate, down, &config, PadStyle::Generic, false)
                    .pressed(ControlAction::VehicleWork)
            );
            // Triggers in aircraft and ship; never a heat pulse while driving.
            let analog = RawPad {
                analog: {
                    let mut a = [0.0; 16];
                    a[PadControl::Rt as usize] = 1.0;
                    a
                },
                ..default()
            };
            let f = sampler.sample(gate, analog, &config, PadStyle::Generic, false);
            assert_eq!(
                f.climb,
                if matches!(kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
                    1.0
                } else {
                    0.0
                }
            );
            gate.device = Some(b);
            assert!(
                !sampler
                    .sample(gate, down, &config, PadStyle::Generic, false)
                    .armed
            );
        }
        let walk = gate(ControllerContext::Walk, a);
        let held = raw(&[PadControl::South]);
        assert!(
            !sampler
                .sample(walk, held, &config, PadStyle::Generic, false)
                .pressed(ControlAction::JumpJetpack)
        );
        sampler.sample(walk, RawPad::default(), &config, PadStyle::Generic, false);
        assert!(
            sampler
                .sample(walk, held, &config, PadStyle::Generic, false)
                .pressed(ControlAction::JumpJetpack)
        );
        let menu = gate(ControllerContext::Menu, a);
        assert!(
            !sampler
                .sample(menu, held, &config, PadStyle::Generic, false)
                .pressed(ControlAction::UiActivate)
        );
        let unfocused = Gate {
            focused: false,
            ..walk
        };
        assert_eq!(
            sampler
                .sample(unfocused, held, &config, PadStyle::Generic, false)
                .move_axes,
            Vec2::ZERO
        );
        assert!(
            !sampler
                .sample(walk, held, &config, PadStyle::Generic, false)
                .held(ControlAction::JumpJetpack)
        );
    }

    fn connect(app: &mut App, id: Entity, vendor: Option<u16>) {
        app.world_mut().write_message(GamepadConnectionEvent::new(
            id,
            GamepadConnection::Connected {
                name: "Controller fixture".into(),
                vendor_id: vendor,
                product_id: None,
            },
        ));
        app.update();
    }
    fn button(app: &mut App, id: Entity, p: PadControl, value: f32) {
        app.world_mut()
            .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                id,
                p.button(),
                value,
            )));
        app.update();
    }
    #[derive(Resource, Default)]
    struct Activated(usize);
    #[test]
    fn e121_native_e181_model_offers_actual_atomic_swap_and_rejects_multi_context_conflict() {
        use crate::studio::bindings::model::Alternative;
        let mut cfg = GamepadConfig::default();
        let original = cfg.clone();
        let offered = cfg
            .offer_native_button(
                ControlAction::UiPrevious,
                Alternative::Primary,
                PadControl::Down,
            )
            .unwrap();
        assert_eq!(
            offered.conflicts,
            vec![(ControlAction::UiNext, Alternative::Primary)]
        );
        let proposal = offered.proposal.unwrap();
        assert_eq!(proposal.changes.len(), 2);
        assert_eq!(cfg, original);
        cfg.apply_controller_proposal(&proposal).unwrap();
        assert!(
            cfg.apply_controller_proposal(&proposal).is_err(),
            "stale proposal rejected"
        );
        assert_eq!(
            cfg.binding(ControlAction::UiPrevious)[0],
            Some(PadControl::Down)
        );
        let bad = cfg
            .offer_native_button(
                ControlAction::Interact,
                Alternative::Primary,
                PadControl::South,
            )
            .unwrap();
        assert!(bad.conflicts.len() > 1 && bad.proposal.is_none());
        assert!(
            cfg.clear_native_slot(ControlAction::UiPrevious, Alternative::Primary)
                .is_err()
        );
        let optional = cfg
            .offer_native_button(
                ControlAction::JumpJetpack,
                Alternative::Secondary,
                PadControl::North,
            )
            .unwrap();
        cfg.apply_controller_proposal(&optional.proposal.unwrap())
            .unwrap();
        cfg.clear_native_slot(ControlAction::JumpJetpack, Alternative::Secondary)
            .unwrap();
        cfg.reset_native_buttons().unwrap();
        for action in ControlAction::ALL {
            assert_eq!(cfg.binding(action), original.binding(action));
        }
    }
    #[test]
    fn e121_confirmed_preference_update_respects_held_neutral_barrier_and_glyphs() {
        use producer_fixture as f;
        let mut a = f::app(crate::session::Role::Guest);
        a.init_resource::<Preferences>();
        let pad = f::connect(&mut a);
        f::button(&mut a, pad, PadControl::South, 1.);
        assert!(
            a.world()
                .resource::<ControllerFrame>()
                .pressed(ControlAction::JumpJetpack)
        );
        let original = a.world().resource::<Preferences>().clone();
        let mut draft = original.clone();
        let a_pair = draft.controller.binding(ControlAction::JumpJetpack);
        let b_pair = draft.controller.binding(ControlAction::PreviousTool);
        draft
            .controller
            .rebind(
                draft.controller.revision,
                &[
                    (ControlAction::JumpJetpack, b_pair),
                    (ControlAction::PreviousTool, a_pair),
                ],
            )
            .unwrap();
        assert_eq!(*a.world().resource::<GamepadConfig>(), original.controller);
        // Existing settings owner replaces the confirmed resource after saving.
        a.insert_resource(draft);
        a.update();
        let frame = a.world().resource::<ControllerFrame>();
        assert!(!frame.armed && !frame.pressed(ControlAction::PreviousTool));
        f::button(&mut a, pad, PadControl::South, 0.);
        f::button(&mut a, pad, PadControl::South, 1.);
        let frame = a.world().resource::<ControllerFrame>();
        assert!(frame.pressed(ControlAction::PreviousTool));
        assert_eq!(
            frame.ui_symbol(
                a.world().resource::<GamepadConfig>(),
                ControlAction::JumpJetpack,
                "Space"
            ),
            "LB"
        );
        f::disconnect(&mut a, pad);
        let frame = a.world().resource::<ControllerFrame>();
        assert_eq!(
            frame.ui_symbol(
                a.world().resource::<GamepadConfig>(),
                ControlAction::JumpJetpack,
                "Space"
            ),
            "Space"
        );
    }
    #[test]
    fn native_gamepad_input_events_own_one_device_and_navigate_real_focus() {
        let mut app = App::new();
        app.add_plugins((bevy::input::InputPlugin, ControllerInputPlugin))
            .insert_resource(InputMode::Play)
            .init_resource::<InputFocus>()
            .init_resource::<Activated>();
        app.world_mut().spawn((
            Window {
                focused: true,
                ..default()
            },
            PrimaryWindow,
        ));
        let a = app.world_mut().spawn_empty().id();
        let b = app.world_mut().spawn_empty().id();
        connect(&mut app, a, Some(0x054c));
        app.update();
        assert_eq!(app.world().resource::<ControllerFrame>().device, Some(a));
        button(&mut app, a, PadControl::South, 1.0);
        let f = app.world().resource::<ControllerFrame>();
        assert!(f.pressed(ControlAction::JumpJetpack));
        assert_eq!(f.glyphs, InputGlyphs::Controller(PadStyle::PlayStation));
        assert_eq!(
            f.ui_symbol(
                app.world().resource::<GamepadConfig>(),
                ControlAction::JumpJetpack,
                "Space"
            ),
            "×"
        );
        app.update();
        assert!(
            !app.world()
                .resource::<ControllerFrame>()
                .pressed(ControlAction::JumpJetpack)
        );
        connect(&mut app, b, Some(0x28de));
        button(&mut app, b, PadControl::South, 1.0);
        assert_eq!(app.world().resource::<ControllerFrame>().device, Some(a));
        app.world_mut().write_message(GamepadConnectionEvent::new(
            a,
            GamepadConnection::Disconnected,
        ));
        app.update();
        app.update();
        let f = app.world().resource::<ControllerFrame>();
        assert_eq!(f.device, Some(b));
        assert!(!f.armed && !f.pressed(ControlAction::JumpJetpack));
        button(&mut app, b, PadControl::South, 0.0);
        app.update();
        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                b,
                bevy::input::gamepad::GamepadAxis::LeftStickY,
                1.0,
            )));
        app.update();
        assert!(app.world().resource::<ControllerFrame>().move_axes.y > 0.8);
        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                b,
                bevy::input::gamepad::GamepadAxis::LeftStickY,
                0.0,
            )));
        app.update();
        // Actual Bevy TabNavigation + native Activate with a disabled child.
        let w = app.world_mut();
        let root = w.spawn(TabGroup::modal()).id();
        let first = w
            .spawn((Button, TabIndex(0), InheritedVisibility::VISIBLE))
            .id();
        let blocked = w
            .spawn((
                Button,
                TabIndex(1),
                InteractionDisabled,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let last = w
            .spawn((Button, TabIndex(2), InheritedVisibility::VISIBLE))
            .observe(|_: On<Activate>, mut count: ResMut<Activated>| count.0 += 1)
            .id();
        w.entity_mut(root).add_children(&[first, blocked, last]);
        w.resource_mut::<InputFocus>()
            .set(first, FocusCause::Navigated);
        w.insert_resource(InputMode::Menu);
        app.update();
        app.update();
        button(&mut app, b, PadControl::Down, 1.0);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(last));
        button(&mut app, b, PadControl::Down, 0.0);
        button(&mut app, b, PadControl::South, 1.0);
        assert_eq!(app.world().resource::<Activated>().0, 1);
        app.update();
        assert_eq!(app.world().resource::<Activated>().0, 1);
        assert!(
            app.world().resource::<ControllerFrame>().glyphs
                == InputGlyphs::Controller(PadStyle::SteamDeck)
        );
    }
}
