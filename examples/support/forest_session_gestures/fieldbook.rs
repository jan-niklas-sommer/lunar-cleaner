//! A passive fieldbook tab. Uses the existing walk input lease and HUD safe area.
//! The selector never grabs focus, the cursor, a camera or movement input.
use super::*;
pub(super) use crate::transport::gesture_wire::Reason as Feedback;
use crate::{
    control_settings::{ControlAction, ControlSettings, KeyboardBinding},
    cozy_hud::{FieldHudContentSet, HudSnapshot, HudViewport},
    locale::Language,
};
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems as Lunex};

#[derive(Clone, Copy, Debug)]
pub(super) struct View {
    pub(super) invite: Option<Kind>,
    pub(super) invite_id: Option<u64>,
    pub(super) own_offer: Option<Kind>,
    pub(super) moment: Option<Kind>,
    pub(super) active: bool,
    pub(super) can_gesture: bool,
    pub(super) gap: [Option<Feedback>; 2],
    pub(super) ping: Option<Marker>,
    pub(super) feedback: Option<Feedback>,
    pub(super) peer_ready: bool,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Marker {
    pub(super) id: u64,
    pub(super) kind: Kind,
    pub(super) mine: bool,
    pub(super) acknowledged: bool,
    pub(super) meters: f32,
    pub(super) bearing: f32,
    /// Actual camera projection in logical viewport pixels. No off-screen clamping.
    pub(super) screen: Option<Vec2>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Send(Kind),
    Accept,
    Decline,
    Cancel,
    Ack,
}

const BASIC: [Kind; 6] = [
    Kind::Wave,
    Kind::HighFive,
    Kind::Cheer,
    Kind::Meet,
    Kind::Help,
    Kind::Find,
];
fn count(moment: Option<Kind>) -> usize {
    BASIC.len() + usize::from(moment.is_some_and(|k| !BASIC.contains(&k)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Device {
    #[default]
    Keys,
    Mouse,
    Pad,
}
#[derive(Clone, Copy, Debug, Default)]
struct Edges {
    device: Option<Device>,
    open: bool,
    send: bool,
    respond: bool,
    back: bool,
    step: i8,
}

// Defaults are preferred independently. Spares never steal another default,
// never use Space/Tab/Escape, and can be assigned only once per device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Keys {
    open: KeyCode,
    yes: KeyCode,
    back: KeyCode,
    prev: KeyCode,
    next: KeyCode,
    middle: bool,
    right: bool,
}
impl Keys {
    fn resolve(s: &ControlSettings) -> Option<Self> {
        use KeyCode::*;
        let free = |k| s.foot_key_free(KeyboardBinding::Key(k));
        let mut spares = [
            KeyH, KeyJ, KeyK, KeyN, KeyU, KeyI, KeyO, KeyQ, KeyT, KeyV, KeyL, KeyC, KeyB, KeyF,
            KeyG, KeyR, KeyE, Digit6, Digit7, Digit8, Digit9, Digit0, Digit1, Digit2, Digit3,
            Digit4, Digit5, ArrowDown, ArrowUp,
        ]
        .into_iter()
        .filter(|&k| free(k));
        let mut take = |k| free(k).then_some(k).or_else(|| spares.next());
        Some(Self {
            open: take(KeyP)?,
            yes: take(Enter)?,
            back: take(KeyX)?,
            prev: take(ArrowLeft)?,
            next: take(ArrowRight)?,
            middle: s.foot_key_free(KeyboardBinding::Mouse(MouseButton::Middle)),
            right: s.foot_key_free(KeyboardBinding::Mouse(MouseButton::Right)),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pad {
    next: GamepadButton,
    yes: GamepadButton,
    back: GamepadButton,
    prev: Option<GamepadButton>,
}
impl Pad {
    fn resolve(s: &ControlSettings) -> Option<Self> {
        use GamepadButton::*;
        // Back is the real walking action, not an additional binding for B.
        // With only two spare buttons keep a single forward cycle and confirm.
        let mut spares = [
            RightThumb,
            LeftTrigger2,
            LeftTrigger,
            RightTrigger,
            LeftThumb,
            South,
            East,
            West,
            DPadUp,
            DPadRight,
            RightTrigger2,
            Select,
            Start,
            DPadLeft,
        ]
        .into_iter()
        .filter(|&b| s.foot_pad_free(b));
        let mut take = |b| s.foot_pad_free(b).then_some(b).or_else(|| spares.next());
        let next = take(DPadDown)?;
        let yes = take(North)?;
        let prev = take(DPadLeft).filter(|b| *b != next && *b != yes);
        Some(Self {
            next,
            yes,
            back: s.pad_button(ControlAction::Back)?,
            prev,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shortcuts {
    keys: Option<Keys>,
    pad: Option<Pad>,
}
impl Shortcuts {
    fn resolve(s: &ControlSettings) -> Self {
        Self {
            keys: Keys::resolve(s),
            pad: Pad::resolve(s),
        }
    }
}

fn controls(
    shortcuts: Shortcuts,
    keys: &ButtonInput<KeyCode>,
    buttons: &ButtonInput<MouseButton>,
    pad: Option<(&Gamepad, global_pad_input::NativePadFrame)>,
    scroll: f32,
) -> Edges {
    let pad = pad.zip(shortcuts.pad);
    let forward = pad.is_some_and(|((p, _), b)| p.just_pressed(b.next));
    let backward = pad.is_some_and(|((p, _), b)| b.prev.is_some_and(|k| p.just_pressed(k)));
    let yes = pad.is_some_and(|((p, _), b)| p.just_pressed(b.yes));
    let back = pad.is_some_and(|((p, frame), b)| frame.back || p.just_pressed(b.back));
    let k = shortcuts.keys;
    let primary = k.is_some_and(|b| keys.just_pressed(b.open));
    let enter = k.is_some_and(|b| keys.just_pressed(b.yes));
    let cancel = k.is_some_and(|b| keys.just_pressed(b.back));
    let prev = k.is_some_and(|b| keys.just_pressed(b.prev));
    let next = k.is_some_and(|b| keys.just_pressed(b.next));
    let middle = k.is_some_and(|b| b.middle && buttons.just_pressed(MouseButton::Middle));
    let right = k.is_some_and(|b| b.right && buttons.just_pressed(MouseButton::Right));
    let scroll = if k.is_some() { scroll } else { 0. };
    let device = if middle || right || scroll != 0. {
        Some(Device::Mouse)
    } else if k.is_some() && keys.get_just_pressed().next().is_some() {
        Some(Device::Keys)
    } else if forward || backward || yes || back || pad.is_some_and(|((_, p), _)| p.wants_capture) {
        Some(Device::Pad)
    } else {
        None
    };
    Edges {
        device,
        open: primary || middle || forward,
        send: primary || middle || enter || yes,
        respond: middle || enter || yes,
        back: cancel || right || back,
        step: i8::from(next || forward || scroll < 0.) - i8::from(prev || backward || scroll > 0.),
    }
}

// Use semantic identities instead of a menu index. A transient village or find
// celebration can disappear at any point, including on the confirmation frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Tab,
    Browse(Kind, Option<Kind>, Option<Feedback>),
    Invite(Kind, u64),
    Waiting(Kind),
    Active,
    Pin {
        id: u64,
        kind: Kind,
        mine: bool,
        seen: bool,
        decimeters: u32,
        sector: usize,
    },
    Moment(Kind),
    Reply(Feedback),
}
impl Marker {
    fn page(self) -> Option<Page> {
        if self.id == 0
            || !self.kind.ping()
            || !self.bearing.is_finite()
            || !self.meters.is_finite()
            || self.meters < 0.
        {
            return None;
        }
        let turn = std::f32::consts::TAU;
        let sector = (self.bearing.rem_euclid(turn) * 8. / turn).round() as usize % 8;
        Some(Page::Pin {
            id: self.id,
            kind: self.kind,
            mine: self.mine,
            seen: self.acknowledged,
            decimeters: (self.meters * 10.).round() as u32,
            sector,
        })
    }
}
#[derive(Resource, Default)]
struct Pocket {
    device: Device,
    bindings: Option<(u64, Shortcuts)>,
    selected: Option<Kind>,
    later: Option<Kind>,
    scroll_lines: f32,
    view: Option<View>,
    // Set only by the HUD after the actual paper, fonts and icon are available.
    presented: Option<Stamp>,
}

impl Pocket {
    fn page(&self, v: View) -> Option<Page> {
        if !v.peer_ready {
            return v.feedback.map(Page::Reply);
        }
        if let Some(k) = v.invite {
            return Some(Page::Invite(k, v.invite_id.filter(|&id| id != 0)?));
        }
        if let Some(k) = v.own_offer {
            return Some(Page::Waiting(k));
        }
        if v.active {
            return Some(Page::Active);
        }
        if let Some(k) = self.selected {
            let hint = if k == Kind::HighFive {
                v.gap[0]
            } else if k.celebration() {
                v.gap[1]
            } else {
                None
            };
            return Some(Page::Browse(k, v.moment, hint));
        }
        if let Some(f) = v.feedback {
            return Some(Page::Reply(f));
        }
        // Keep the compass and marker controls available. An acknowledged
        // find expires together with its reply, before the optional moment.
        if let Some(pin) = v.ping.and_then(Marker::page) {
            return Some(pin);
        }
        Some(
            v.moment
                .filter(|m| Some(*m) != self.later)
                .map_or(Page::Tab, Page::Moment),
        )
    }

    fn step(&mut self, v: View, e: Edges) -> Option<Choice> {
        self.view = Some(v);
        if let Some(device) = e.device {
            self.device = device;
        }
        if v.moment != self.later {
            self.later = None;
        }
        if v.moment.is_some() && (v.invite == v.moment || v.own_offer == v.moment) {
            self.later = v.moment;
        }
        if !v.peer_ready
            || v.invite.is_some()
            || v.own_offer.is_some()
            || v.active
            || self
                .selected
                .is_some_and(|k| !BASIC.contains(&k) && Some(k) != v.moment)
        {
            self.selected = None;
        }
        let current = self.page(v)?;
        if !v.peer_ready {
            return None;
        }
        let shown = self.presented.is_some_and(|s| s.page == current);
        let hands_were_free = self.presented.is_some_and(|s| s.can_gesture);
        match current {
            Page::Invite(..) => {
                // A just-arrived invitation must never inherit an edge meant
                // for a ping, an older offer, a menu, or the selector itself.
                if !shown {
                    return None;
                }
                if e.back {
                    return Some(Choice::Decline);
                }
                return (e.respond && v.can_gesture && hands_were_free).then_some(Choice::Accept);
            }
            Page::Waiting(_) | Page::Active => return (e.back && shown).then_some(Choice::Cancel),
            Page::Moment(k) if e.back && shown => self.later = Some(k),
            Page::Browse(k, moment, hint) => {
                if e.back {
                    self.selected = None;
                } else if e.step != 0 {
                    let i = BASIC.iter().position(|&b| b == k).unwrap_or(BASIC.len());
                    let next = (i as isize + isize::from(e.step)).rem_euclid(count(moment) as isize)
                        as usize;
                    self.selected = BASIC.get(next).copied().or(moment);
                } else if e.send
                    && shown
                    && hint.is_none()
                    && (k.ping() || v.can_gesture && hands_were_free)
                {
                    self.selected = None;
                    return Some(Choice::Send(k));
                }
                return None;
            }
            Page::Pin {
                id,
                kind,
                mine,
                seen,
                ..
            } => {
                // Distance/heading may change every frame. The marker must
                // still be the same accepted intent, including its author.
                let same = matches!(self.presented.map(|s| s.page), Some(Page::Pin { id: old, kind: k, mine: own, seen: ack, .. })
                    if (old, k, own, ack) == (id, kind, mine, seen));
                if e.back {
                    return (same && mine).then_some(Choice::Cancel);
                }
                if e.respond && !mine && !seen {
                    return same.then_some(Choice::Ack);
                }
            }
            _ => {}
        }
        if e.open && !e.back {
            let occasion = v.moment.filter(|m| Some(*m) != self.later);
            self.selected = Some(occasion.unwrap_or(if v.can_gesture {
                Kind::Wave
            } else {
                Kind::Meet
            }));
            self.scroll_lines = 0.;
        }
        None
    }
}

pub(super) fn clear(w: &mut World) {
    if let Some(mut pocket) = w.get_resource_mut::<Pocket>() {
        *pocket = Pocket::default();
    }
}

pub(super) fn selecting(w: &World) -> bool {
    w.get_resource::<Pocket>()
        .is_some_and(|p| p.selected.is_some())
}

fn input_ready(settings: &ControlSettings, gate: Option<&NativeControlGate>) -> bool {
    !settings.blocked() && gate.is_none_or(|g| !g.blocked() && g.revision == settings.revision())
}

pub(super) fn update(w: &mut World, view: Option<View>) -> Option<Choice> {
    let Some(v) = view else {
        clear(w);
        return None;
    };
    let Some(map) = w
        .get_resource::<native_interface::NativeMapFrame>()
        .filter(|m| !m.blocks_input())
    else {
        clear(w);
        return None;
    };
    let Some(settings) = w
        .get_resource::<ControlSettings>()
        .filter(|s| input_ready(s, w.get_resource::<NativeControlGate>()))
    else {
        clear(w);
        return None;
    };
    let pad = map
        .accepted_pad()
        .filter(|_| settings.allows_pad())
        .and_then(|id| w.get::<Gamepad>(id))
        .zip(map.gameplay_pad());
    if pad.is_none() && !settings.allows_keyboard() {
        clear(w);
        return None;
    }
    let pocket = w.get_resource::<Pocket>()?;
    let revision = settings.revision();
    let bindings = match pocket.bindings {
        Some((old, b)) if old == revision => b,
        Some(_) => {
            // A previously displayed choice cannot survive a settings switch.
            clear(w);
            return None;
        }
        None => Shortcuts::resolve(settings),
    };
    let keys = w.get_resource::<ButtonInput<KeyCode>>()?;
    let mouse = w.get_resource::<ButtonInput<MouseButton>>()?;
    let lines = w
        .get_resource::<AccumulatedMouseScroll>()
        .zip(w.get_resource::<MouseScrollPixelsPerLine>())
        .map_or(0., |(scroll, rate)| scroll.to_lines(rate).delta.y);
    let delta = if bindings.keys.is_some() && pocket.selected.is_some() && lines.is_finite() {
        pocket.scroll_lines + lines
    } else {
        0.
    };
    let mut edges = controls(bindings, keys, mouse, pad, delta.trunc());
    if bindings.keys.is_none() && pad.is_some() {
        edges.device = Some(Device::Pad);
    } else if pocket.device == Device::Pad && (pad.is_none() || bindings.pad.is_none()) {
        edges.device.get_or_insert(Device::Keys);
    }
    let mut pocket = w.resource_mut::<Pocket>();
    pocket.bindings = Some((revision, bindings));
    pocket.scroll_lines = delta.fract();
    pocket.step(v, edges)
}

const TAB: &str = "studio/cozy/hud/price.png";
const NOTE: &str = "studio/cozy/hud/scan.png";
const DUO: &str = "studio/cozy/menus/icon-duo.png";
const INFO: &str = "studio/cozy/icons/heater/raster/erklaeren-48.png";
fn icon(k: Kind) -> &'static str {
    match k {
        Kind::Wave => "studio/cozy/menus/glutchen-sticker.png",
        Kind::HighFive => DUO,
        Kind::Cheer => "studio/cozy/icons/heater/raster/jubeln-48.png",
        Kind::Village => "studio/cozy/icons/status/raster/nav-homebase-48.png",
        Kind::Discovery | Kind::Find => "studio/cozy/icons/status/raster/ice-crystal-48.png",
        Kind::Meet => "studio/cozy/icons/status/raster/nav-map-48.png",
        Kind::Help => "studio/cozy/icons/status/raster/ice-snow-48.png",
    }
}

fn action(k: Kind, l: Language) -> (&'static str, &'static str) {
    match k {
        Kind::Wave => (
            l.text("Winken", "Wave"),
            l.text("Ein kurzes Hallo", "A little hello"),
        ),
        Kind::HighFive => (
            "High Five",
            l.text("Die Hände erreichen sich!", "Your hands can reach!"),
        ),
        Kind::Cheer => (
            l.text("Zusammen jubeln", "Cheer together"),
            l.text("Lust auf eine kleine Feier?", "Feel like celebrating?"),
        ),
        Kind::Village => (
            l.text("Dorffest feiern", "Village celebration"),
            l.text("Das Dorf ist wieder frei!", "The village is clear!"),
        ),
        Kind::Discovery => (
            l.text("Fund bestaunen", "Admire the find"),
            l.text("Gemeinsam staunen", "Share a moment of wonder"),
        ),
        Kind::Meet => (
            l.text("Hier treffen", "Meet here"),
            l.text("Treffpunkt markieren", "Mark a meeting spot"),
        ),
        Kind::Help => (
            l.text("Hier auftauen", "Thaw here"),
            l.text("Um Hilfe bitten", "Ask for a hand"),
        ),
        Kind::Find => (
            l.text("Fund zeigen", "Show a find"),
            l.text("Mit freier Hand zeigen", "Point with an empty hand"),
        ),
    }
}

fn feedback(f: Feedback, l: Language) -> (&'static str, &'static str) {
    match f {
        Feedback::Refused => (
            l.text("Ein andermal", "Another time"),
            l.text("Einladung abgelehnt", "Invitation declined"),
        ),
        Feedback::Ended => (
            l.text("Geste beendet", "Gesture ended"),
            l.text("Bis zum nächsten Mal!", "See you next time!"),
        ),
        Feedback::TooFar => (
            l.text("Abstand prüfen", "Check the gap"),
            l.text("Geht etwas näher zusammen", "Move a little closer"),
        ),
        Feedback::FaceEachOther => (
            l.text("Schaut euch an", "Face each other"),
            l.text("Stellt euch gegenüber", "Stand face to face"),
        ),
        Feedback::Busy => (
            l.text("Eins nach dem anderen", "One at a time"),
            l.text("Kurz stehen bleiben", "Stand still for a moment"),
        ),
        Feedback::Expired => (
            l.text("Schon vorbei", "Time’s up"),
            l.text("Versuch es noch einmal", "Try again"),
        ),
        Feedback::NoTarget => (
            l.text("Kein Ziel in Sicht", "No target in sight"),
            l.text(
                "Auf eine Stelle am Boden zielen",
                "Aim at a spot on the ground",
            ),
        ),
        Feedback::Acknowledged => (
            l.text("Ping bestätigt", "Ping acknowledged"),
            l.text("Nachricht angekommen!", "Message received!"),
        ),
        Feedback::FreeHands => (
            l.text("Hände frei?", "Hands free?"),
            l.text("Beide Atem wählen", "Both select Breath"),
        ),
        Feedback::Blocked => (
            l.text("Hier geht es nicht", "No room here"),
            l.text("Sucht euch eine freie Stelle", "Find a clear spot"),
        ),
        Feedback::StepBack => (
            l.text("Etwas mehr Platz", "A little more space"),
            l.text("Geht einen Schritt zurück", "Take a step back"),
        ),
    }
}
fn hands(l: Language) -> &'static str {
    l.text(
        "Atem wählen und stillstehen",
        "Select Breath and stand still",
    )
}
fn direction(sector: usize, l: Language) -> &'static str {
    let (de, en) = [
        ("geradeaus", "straight ahead"),
        ("vorn rechts", "ahead right"),
        ("rechts", "right"),
        ("hinten rechts", "behind right"),
        ("hinter dir", "behind you"),
        ("hinten links", "behind left"),
        ("links", "left"),
        ("vorn links", "ahead left"),
    ][sector];
    l.text(de, en)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    page: Page,
    device: Device,
    bindings: Shortcuts,
    lang: Language,
    can_gesture: bool,
}
struct Letter {
    picture: &'static str,
    lines: [String; 4],
}

struct Hints {
    open: String,
    more: String,
    yes: String,
    back: String,
    nav: String,
    ok: String,
    cancel: String,
}
fn key_tag(key: KeyCode, lang: Language) -> String {
    match key {
        KeyCode::ArrowLeft => "←".into(),
        KeyCode::ArrowRight => "→".into(),
        KeyCode::ArrowUp => "↑".into(),
        KeyCode::ArrowDown => "↓".into(),
        _ => {
            crate::control_settings::keyboard_label(KeyboardBinding::Key(key), lang == Language::En)
        }
    }
}
fn pad_tag(button: GamepadButton, lang: Language) -> String {
    match button {
        GamepadButton::DPadLeft => "←".into(),
        GamepadButton::DPadRight => "→".into(),
        GamepadButton::DPadUp => "↑".into(),
        GamepadButton::DPadDown => "↓".into(),
        _ => {
            let label = crate::control_settings::pad_label(button, lang == Language::En);
            label.split(" / ").next().unwrap_or(&label).into()
        }
    }
}
impl Stamp {
    fn hints(self) -> Option<Hints> {
        let l = self.lang;
        if self.device == Device::Pad {
            let b = self.bindings.pad?;
            let next = pad_tag(b.next, l);
            let open = if matches!(
                b.next,
                GamepadButton::DPadDown
                    | GamepadButton::DPadLeft
                    | GamepadButton::DPadUp
                    | GamepadButton::DPadRight
            ) {
                format!("D-Pad {next}")
            } else {
                next.clone()
            };
            let yes = pad_tag(b.yes, l);
            let back = pad_tag(b.back, l);
            let nav = match b.prev {
                Some(GamepadButton::DPadLeft)
                    if b.next == GamepadButton::DPadDown
                        && b.yes == GamepadButton::North
                        && b.back == GamepadButton::East =>
                {
                    "D-Pad ← ↓".into()
                }
                Some(prev) => format!("{} {next}", pad_tag(prev, l)),
                None => next,
            };
            return Some(Hints {
                more: open.clone(),
                open,
                ok: yes.clone(),
                yes,
                cancel: back.clone(),
                back,
                nav,
            });
        }
        let b = self.bindings.keys?;
        let mouse = self.device == Device::Mouse;
        let middle = l.text("MMT", "MMB");
        let right = l.text("RMT", "RMB");
        let more = key_tag(b.open, l);
        let yes = key_tag(b.yes, l);
        let back = key_tag(b.back, l);
        let nav = if mouse {
            l.text("Rad", "Wheel").into()
        } else {
            format!("{} {}", key_tag(b.prev, l), key_tag(b.next, l))
        };
        Some(Hints {
            open: if b.middle {
                format!("{more} / {middle}")
            } else {
                more.clone()
            },
            ok: if mouse && b.middle {
                middle.into()
            } else {
                more.clone()
            },
            more,
            nav,
            yes: if b.middle {
                format!("{yes} / {middle}")
            } else {
                yes
            },
            cancel: if mouse && b.right {
                right.into()
            } else {
                back.clone()
            },
            back: if b.right {
                format!("{back} / {right}")
            } else {
                back
            },
        })
    }
    fn letter(self) -> Letter {
        let l = self.lang;
        let Some(Hints {
            open,
            more,
            yes,
            back,
            nav,
            ok,
            cancel,
        }) = self.hints()
        else {
            let hint = if self.device == Device::Pad {
                l.text("2 Pad-Tasten freigeben", "Free 2 controller buttons")
            } else {
                l.text("Tastenbelegung prüfen", "Check key bindings")
            };
            return Letter {
                picture: INFO,
                lines: [
                    String::new(),
                    l.text("Feldpost", "Field notes").into(),
                    String::new(),
                    hint.into(),
                ],
            };
        };
        let hint = format!(
            "{open}   ·   {}",
            l.text("Gesten & Pings", "Gestures & pings")
        );
        let stop = format!("{back}   ·   {}", l.text("Abbrechen", "Cancel"));
        let (picture, heading, title, detail, keys) = match self.page {
            Page::Tab => (DUO, String::new(), "", String::new(), hint),
            Page::Active => (DUO, String::new(), "", String::new(), stop),
            Page::Browse(k, moment, gap) => {
                let (title, line) = action(k, l);
                let number = BASIC.iter().position(|&b| b == k).unwrap_or(BASIC.len()) + 1;
                let count = count(moment);
                let category = if k.ping() {
                    "PING"
                } else {
                    l.text("GESTE", "GESTURE")
                };
                let blocked = (!self.can_gesture || gap.is_some()) && !k.ping();
                let send = match k {
                    Kind::Wave | Kind::Find | Kind::Meet | Kind::Help => l.text("Senden", "Send"),
                    _ => l.text("Einladen", "Invite"),
                };
                // Remapped controllers can include long labels like Select.
                let separator = if self.device == Device::Pad {
                    " · "
                } else {
                    "   ·   "
                };
                let mut keys = format!("{nav}  {}", l.text("Wahl", "Select"));
                if !blocked {
                    keys.push_str(&format!("{separator}{ok}  {send}"));
                }
                keys.push_str(&format!(
                    "{separator}{cancel}  {}",
                    l.text("Zurück", "Back")
                ));
                (
                    icon(k),
                    format!("{category}   ·   {number} / {count}"),
                    title,
                    if !self.can_gesture && !k.ping() {
                        hands(l)
                    } else if let Some(reason) = gap {
                        feedback(reason, l).1
                    } else {
                        line
                    }
                    .into(),
                    keys,
                )
            }
            Page::Invite(k, _) => {
                let keys = if self.can_gesture {
                    format!(
                        "{yes}  {}    ·    {back}  {}",
                        l.text("Ja", "Yes"),
                        l.text("Nein", "No")
                    )
                } else {
                    format!("{back}   ·   {}", l.text("Ablehnen", "Decline"))
                };
                (
                    icon(k),
                    l.text("EINLADUNG", "INVITATION").into(),
                    action(k, l).0,
                    if self.can_gesture {
                        l.text("Machst du mit?", "Want to join in?")
                    } else {
                        hands(l)
                    }
                    .into(),
                    keys,
                )
            }
            Page::Waiting(k) => (
                icon(k),
                l.text("EINGELADEN", "INVITE SENT").into(),
                action(k, l).0,
                l.text("Warte auf Antwort", "Waiting for a reply").into(),
                stop,
            ),
            Page::Moment(k) => (
                icon(k),
                l.text("EUER MOMENT", "YOUR MOMENT").into(),
                action(k, l).0,
                if !self.can_gesture {
                    hands(l)
                } else if k == Kind::Cheer {
                    l.text("Gebiet befreit!", "Area cleared!")
                } else {
                    action(k, l).1
                }
                .into(),
                format!(
                    "{open}  {}   ·   {back}  {}",
                    l.text("Auswahl", "Choose"),
                    l.text("Später", "Later")
                ),
            ),
            Page::Pin {
                kind,
                mine,
                seen,
                decimeters,
                sector,
                ..
            } => {
                let owner = if mine {
                    l.text("DEIN PING", "YOUR PING")
                } else {
                    l.text("TEAM-PING", "TEAM PING")
                };
                let heading = if seen {
                    format!("{owner}   ·   {}", l.text("GESEHEN", "SEEN"))
                } else {
                    owner.into()
                };
                let keys = if mine {
                    format!(
                        "{back}  {}   ·   {open}  {}",
                        l.text("Entfernen", "Clear"),
                        l.text("Mehr", "More")
                    )
                } else if !seen {
                    format!(
                        "{yes}  {}   ·   {}  {}",
                        l.text("Gesehen", "Got it"),
                        more,
                        l.text("Mehr", "More")
                    )
                } else {
                    hint
                };
                let title = match (kind, mine) {
                    (Kind::Meet, false) => l.text("Treffen wir uns hier?", "Meet me here?"),
                    (Kind::Help, false) => {
                        l.text("Hilfst du beim Auftauen?", "Help thaw this spot?")
                    }
                    (Kind::Find, false) => l.text("Schau mal hier!", "Look over here!"),
                    _ => action(kind, l).0,
                };
                let location = if decimeters == 0 {
                    l.text("Genau hier", "Right here").into()
                } else {
                    let distance = l.plain_decimal(f64::from(decimeters) / 10., 1);
                    format!("{}   ·   {distance} m", direction(sector, l))
                };
                (icon(kind), heading, title, location, keys)
            }
            Page::Reply(f) => {
                let (title, detail) = feedback(f, l);
                (
                    INFO,
                    l.text("FELDPOST", "FIELD NOTES").into(),
                    title,
                    detail.into(),
                    hint,
                )
            }
        };
        Letter {
            picture,
            lines: [heading, title.into(), detail, keys],
        }
    }
}

// Same two paper cuts, 14 px safe margin, Fira and ink as the native Lunex
// field HUD. No interactive UI node, extra camera or second notice owner.
#[derive(Component)]
struct SheetRoot;
#[derive(Component)]
struct Usable;
#[derive(Component)]
struct Caption(usize);
#[derive(Component)]
struct Sticker;
#[derive(Component)]
struct Needle;
#[derive(Component)]
struct TargetPin;
const PIN: f32 = 32.;

fn pin_origin(point: Vec2, viewport: Vec2, safe: Vec2, dock: Dock) -> Option<Vec2> {
    let mid = viewport * 0.5;
    let area = Rect::from_center_size(mid, safe);
    if !point.is_finite() || !area.contains(point) {
        return None;
    }
    // Float over the target. Leave the 23 px crosshair and its surround free
    // even when moving the aim through a pin just below the centre.
    let mut center = (point - Vec2::Y * 34.).round();
    if (center - mid).abs().max_element() < 34. {
        center.y = mid.y - 34.;
    }
    let bounds = Rect::from_center_size(center, Vec2::splat(PIN));
    let overlaps = |corner: Vec2, size: Vec2| {
        !bounds
            .intersect(Rect::from_corners(corner, corner + size))
            .is_empty()
    };
    let x = area.min.x;
    let y = area.min.y;
    let notice = Vec2::new(mid.x - 135., y + if safe.x < 815. { 111. } else { 0. });
    (area.contains(bounds.min)
        && area.contains(bounds.max)
        && !overlaps(area.min, Vec2::new(231., 100.))
        && !overlaps(Vec2::new(area.max.x - 191., y), Vec2::new(191., 63.))
        && !overlaps(notice, Vec2::new(270., 51.))
        && !overlaps(Vec2::new(x, area.max.y - 81.), Vec2::new(258., 81.))
        && !overlaps(area.max - Vec2::new(245., 99.), Vec2::new(245., 99.))
        && !overlaps(dock.origin(viewport, safe), dock.size()))
    .then_some(bounds.min)
}
#[derive(Component, Clone, Copy, PartialEq)]
enum Dock {
    Tab,
    Letter,
}
impl Dock {
    fn size(self) -> Vec2 {
        match self {
            Self::Tab => Vec2::new(272., 40.),
            Self::Letter => Vec2::new(352., 138.),
        }
    }
    fn origin(self, viewport: Vec2, safe: Vec2) -> Vec2 {
        let inset = (viewport - safe) * 0.5;
        let size = self.size();
        // Keep clear of the 258 px device and 245 x 99 px scan card.
        let lift = if safe.x < size.x + 2. * (258. + 12.) {
            99. + 12.
        } else {
            0.
        };
        Vec2::new(
            (viewport.x - size.x) * 0.5,
            viewport.y - inset.y - size.y - lift,
        )
        .round()
    }
}
#[derive(Resource)]
struct Pictures(
    std::collections::BTreeMap<&'static str, Handle<Image>>,
    [Handle<Font>; 2],
);
fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}
fn spawn(mut c: Commands, assets: Res<AssetServer>) {
    const INK: Color = Color::srgb_u8(23, 61, 66);
    const MUTED: Color = Color::srgb_u8(66, 90, 81);
    const RUST: Color = Color::srgb_u8(126, 65, 41);
    let paths = [
        TAB,
        NOTE,
        DUO,
        INFO,
        icon(Kind::Wave),
        icon(Kind::Cheer),
        icon(Kind::Village),
        icon(Kind::Find),
        icon(Kind::Meet),
        icon(Kind::Help),
    ];
    let regular: Handle<Font> = assets.load("fonts/FiraSans-Regular.ttf");
    let bold: Handle<Font> = assets.load("fonts/FiraSans-Bold.ttf");
    let pictures = Pictures(
        paths.into_iter().map(|p| (p, assets.load(p))).collect(),
        [regular.clone(), bold.clone()],
    );
    c.spawn((
        Name::new("Feldpost · Ziel"),
        TargetPin,
        Pickable::IGNORE,
        GlobalZIndex(-2),
        ImageNode::new(pictures.0[icon(Kind::Meet)].clone()),
        Node {
            display: Display::None,
            ..rect(0., 0., PIN, PIN)
        },
    ));
    c.spawn((
        SheetRoot,
        UiLayoutRoot::new_2d(),
        Dimension::from((1280., 720.)),
        Pickable::IGNORE,
    ))
    .with_child((
        Usable,
        UiLayout::boundary()
            .pos1(Ab(14.))
            .pos2(Rl(100.) - Ab(14.))
            .pack(),
        Pickable::IGNORE,
    ));
    for (dock, path) in [(Dock::Tab, TAB), (Dock::Letter, NOTE)] {
        let size = dock.size();
        let root = c
            .spawn((
                Name::new("Feldpost"),
                dock,
                Pickable::IGNORE,
                Visibility::Hidden,
                GlobalZIndex(-1),
                ImageNode::new(pictures.0[path].clone()),
                rect(0., 0., size.x, size.y),
            ))
            .id();
        if dock == Dock::Tab {
            c.spawn((
                ChildOf(root),
                Pickable::IGNORE,
                ImageNode::new(pictures.0[DUO].clone()),
                rect(14., 4., 32., 32.),
            ));
        } else {
            c.spawn((
                ChildOf(root),
                Pickable::IGNORE,
                Sticker,
                ImageNode::new(pictures.0[DUO].clone()),
                rect(22., 49., 48., 48.),
            ));
            // Fira Sans includes the vertical arrow. Rotate it around its
            // actual node centre instead of requesting missing diagonal glyphs.
            c.spawn((
                ChildOf(root),
                Pickable::IGNORE,
                Needle,
                Visibility::Hidden,
                Text::new("↑"),
                TextLayout::no_wrap().with_justify(Justify::Center),
                TextFont {
                    font: bold.clone().into(),
                    ..TextFont::from_font_size(22.)
                },
                TextColor(INK),
                rect(280., 12., 28., 28.),
            ));
        }
        let mut label = |index, x, y, width, font: &Handle<Font>, pt, color| {
            let slot = Node {
                justify_content: if index == 3 {
                    JustifyContent::Center
                } else {
                    JustifyContent::Start
                },
                align_items: AlignItems::Center,
                ..rect(x, y, width, pt * 1.4)
            };
            c.spawn((ChildOf(root), Pickable::IGNORE, slot))
                .with_child((
                    Pickable::IGNORE,
                    Caption(index),
                    Text::new(""),
                    TextLayout::no_wrap(),
                    TextFont {
                        font: font.clone().into(),
                        ..TextFont::from_font_size(pt)
                    },
                    TextColor(color),
                ));
        };
        match dock {
            Dock::Tab => label(3, 43., 10., 208., &bold, 14., INK),
            Dock::Letter => {
                label(0, 90., 16., 228., &bold, 13., RUST);
                label(1, 83., 41., 246., &bold, 19., INK);
                label(2, 83., 68., 246., &regular, 15., MUTED);
                label(3, 21., 96., 310., &bold, 14., INK);
            }
        }
    }
    c.insert_resource(pictures);
}

fn draw(
    mut pocket: ResMut<Pocket>,
    hud: Res<HudSnapshot>,
    viewport: Res<HudViewport>,
    lang: Res<cozy_menu::ForestBookLanguage>,
    art: Res<Pictures>,
    assets: Res<AssetServer>,
    mut dimensions: Single<&mut Dimension, With<SheetRoot>>,
    mut docks: Query<(&Dock, &mut Visibility), Without<Needle>>,
    mut labels: Query<(&Caption, &mut Text)>,
    mut sticker: Single<(&mut ImageNode, &mut Node), With<Sticker>>,
    mut needle: Single<(&mut UiTransform, &mut Visibility), With<Needle>>,
    mut failed: Local<Option<&'static str>>,
) {
    if ***dimensions != viewport.0 {
        ***dimensions = viewport.0;
    }
    let next = pocket.view.filter(|_| hud.active).and_then(|v| {
        Some(Stamp {
            page: pocket.page(v)?,
            device: pocket.device,
            bindings: pocket.bindings?.1,
            lang: lang.0,
            can_gesture: v.can_gesture,
        })
    });
    let rise = pocket.selected.is_some() && !hud.reduced_motion;
    let y = px(if rise { 46. } else { 49. });
    if sticker.1.top != y {
        sticker.1.top = y;
    }
    // The precise heading follows every real camera turn even between two
    // identical, rounded distance labels. Bevy UI rotates clockwise.
    let show_needle = matches!(
        next.map(|s| s.page),
        Some(Page::Pin {
            decimeters: 1..,
            ..
        })
    );
    if show_needle && let Some(marker) = pocket.view.and_then(|v| v.ping) {
        let rotation = Rot2::radians(marker.bearing);
        if needle.0.rotation != rotation {
            needle.0.rotation = rotation;
        }
    }
    if pocket.presented == next
        && (next.is_some() || docks.iter().all(|(_, v)| *v == Visibility::Hidden))
    {
        return;
    }
    let visible = next.and_then(|s| {
        let letter = s.letter();
        let tab = matches!(s.page, Page::Tab | Page::Active);
        let mut loaded = |name, id: bevy::asset::UntypedAssetId| {
            if assets.is_loaded_with_dependencies(id) {
                return true;
            }
            if *failed != Some(name) && assets.load_state(id).is_failed() {
                error!("Feldpost: fehlendes Asset {name}");
                *failed = Some(name);
            }
            false
        };
        // A button edge cannot confirm an invitation on a blank or
        // half-loaded sheet. Wait for the caption, drawing and paper.
        let paper = if tab { TAB } else { NOTE };
        let image = &art.0[letter.picture];
        if !loaded(paper, art.0[paper].id().into())
            || !loaded(letter.picture, image.id().into())
            || !loaded("FiraSans-Bold", art.1[1].id().into())
            || !tab && !loaded("FiraSans-Regular", art.1[0].id().into())
        {
            return None;
        }
        if sticker.0.image != *image {
            sticker.0.image = image.clone();
        }
        for (row, mut text) in &mut labels {
            if text.0 != letter.lines[row.0] {
                text.0.clone_from(&letter.lines[row.0]);
            }
        }
        Some(if tab { Dock::Tab } else { Dock::Letter })
    });
    for (&dock, mut visibility) in &mut docks {
        visibility.set_if_neq(if visible == Some(dock) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    pocket.presented = next.filter(|_| visible.is_some());
    needle.1.set_if_neq(if show_needle && visible.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

fn position(
    viewport: Res<HudViewport>,
    safe: Single<&Dimension, With<Usable>>,
    mut docks: Query<(&Dock, &mut Node), Without<TargetPin>>,
    pocket: Res<Pocket>,
    art: Res<Pictures>,
    pin: Single<(&mut Node, &mut ImageNode), With<TargetPin>>,
) {
    let area = Vec2::new(safe.x, safe.y);
    let valid = area.is_finite() && area.min_element() > 0.;
    let projection = pocket.presented.filter(|_| valid).and_then(|s| {
        let dock = if matches!(s.page, Page::Tab | Page::Active) {
            Dock::Tab
        } else {
            Dock::Letter
        };
        let m = pocket.view.filter(|v| v.peer_ready)?.ping?;
        m.page()?;
        Some((
            pin_origin(m.screen?, viewport.0, area, dock)?,
            &art.0[icon(m.kind)],
        ))
    });
    let (mut node, mut image) = pin.into_inner();
    if let Some((origin, texture)) = projection {
        let (x, y) = (px(origin.x), px(origin.y));
        if (node.left, node.top) != (x, y) {
            node.left = x;
            node.top = y;
        }
        if image.image != *texture {
            image.image = texture.clone();
        }
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    } else if node.display != Display::None {
        node.display = Display::None;
    }
    if !valid {
        return;
    }
    for (&dock, mut node) in &mut docks {
        let origin = dock.origin(viewport.0, area);
        let (x, y) = (px(origin.x), px(origin.y));
        if (node.left, node.top) != (x, y) {
            node.left = x;
            node.top = y;
        }
    }
}
pub(super) fn install(app: &mut App) {
    app.init_resource::<Pocket>()
        .add_systems(Startup, spawn)
        .add_systems(Update, draw.after(FieldHudContentSet).after(super::step))
        .add_systems(
            PostUpdate,
            position
                .after(Lunex::Compute)
                .before(bevy::ui::UiSystems::Prepare),
        );
}

#[cfg(test)]
pub(super) fn review_selection(w: &mut World, v: View) {
    let press = match w.resource::<Pocket>().selected {
        None => Some(KeyCode::KeyP),
        Some(Kind::Wave) => Some(KeyCode::ArrowRight),
        _ => None,
    };
    if let Some(key) = press {
        w.resource_mut::<ButtonInput<KeyCode>>().press(key);
    }
    assert!(update(w, Some(v)).is_none());
    if let Some(key) = press {
        w.resource_mut::<ButtonInput<KeyCode>>().release(key);
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
#[cfg(test)]
#[path = "fieldbook_tests.rs"]
mod tests;
