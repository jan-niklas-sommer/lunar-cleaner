//! Small, transient V8 actions. The ordinary Forest envelope checks the
//! endpoint, role, world and fresh session before these values are exposed.
//! Only the Host supplies a target, a contact, or an animation window.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Actor {
    Host,
    Guest,
}

impl Actor {
    pub const BOTH: [Self; 2] = [Self::Host, Self::Guest];
    pub fn index(self) -> usize {
        match self {
            Self::Host => 0,
            Self::Guest => 1,
        }
    }
    pub fn other(self) -> Self {
        match self {
            Self::Host => Self::Guest,
            Self::Guest => Self::Host,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Kind {
    Wave,
    HighFive,
    Cheer,
    Village,
    Discovery,
    Meet,
    Help,
    Find,
}
impl Kind {
    pub fn ping(self) -> bool {
        matches!(self, Self::Meet | Self::Help | Self::Find)
    }
    pub fn celebration(self) -> bool {
        matches!(self, Self::Cheer | Self::Village | Self::Discovery)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Action {
    Ready,
    Send(Kind),
    Accept(u64),
    Decline(u64),
    Cancel(u64),
    Ack(u64),
    /// Lost input lease, movement or tool use. Cannot initiate anything.
    Interrupt,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Command {
    /// Monotonic within the authenticated binding, unrelated to paid orders.
    pub sequence: u64,
    pub action: Action,
}
impl Command {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.sequence == 0
            || matches!(
                self.action,
                Action::Accept(0) | Action::Decline(0) | Action::Cancel(0) | Action::Ack(0)
            )
        {
            return Err("invalid Forest gesture sequence or reference");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Window {
    /// Stable Host token, never reused in this session.
    pub id: u64,
    pub start: u64,
    pub end: u64,
}
impl Window {
    pub fn live(self, tick: u64) -> bool {
        self.start <= tick && tick < self.end
    }
    pub fn phase(self, tick: f64) -> Option<f32> {
        let age = tick - self.start as f64;
        let duration = self.end.checked_sub(self.start)? as f64;
        (0.0..duration)
            .contains(&age)
            .then(|| (age / duration) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Touch {
    pub point: DVec3,
    pub normal: DVec3,
    pub up: DVec3,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pair {
    pub span: Window,
    pub from: Actor,
    pub kind: Kind,
    pub playing: bool,
    pub touch: Option<Touch>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Solo {
    pub span: Window,
    /// None means a wave. A direction is never a guest-selected position.
    pub point: Option<DVec3>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marker {
    pub span: Window,
    pub kind: Kind,
    pub point: DVec3,
    pub acknowledged: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Moment {
    pub span: Window,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Reason {
    Refused,
    Ended,
    TooFar,
    FaceEachOther,
    Busy,
    Expired,
    NoTarget,
    Acknowledged,
    FreeHands,
    Blocked,
    StepBack,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub span: Window,
    pub to: Option<Actor>,
    pub reason: Reason,
}

/// Full bounded *presentation* on changes only. A guest may discard all
/// but the newest sample. Nothing is kept in the world snapshot or replay.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub revision: u64,
    pub tick: u64,
    pub ready: bool,
    pub pair: Option<Pair>,
    pub solos: [Option<Solo>; 2],
    pub markers: [Option<Marker>; 2],
    pub moment: Option<Moment>,
    pub note: Option<Note>,
}

fn point_valid(p: DVec3) -> bool {
    p.is_finite() && (1.0..=1.0e12).contains(&p.length())
}
fn unit(v: DVec3) -> bool {
    (v.length_squared() - 1.).abs() <= 1e-6
}

impl Snapshot {
    pub const fn welcome() -> Self {
        Self {
            revision: 1,
            tick: 0,
            ready: false,
            pair: None,
            solos: [None; 2],
            markers: [None; 2],
            moment: None,
            note: None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.ready {
            return if self == &Self::welcome() {
                Ok(())
            } else {
                Err("invalid gesture greeting")
            };
        }
        let valid = |w: Window| {
            w.id != 0
                && w.id <= self.revision
                && w.live(self.tick)
                && w.end - w.start <= 600 * u64::from(crate::global_world_time::WORLD_TICK_HZ)
        };
        if self.revision < 2
            || self
                .moment
                .is_some_and(|m| !valid(m.span) || !m.kind.celebration())
            || self.note.is_some_and(|n| !valid(n.span))
        {
            return Err("invalid gesture notice");
        }
        for m in self.markers.iter().flatten() {
            if !valid(m.span) || !m.kind.ping() || !point_valid(m.point) {
                return Err("invalid gesture marker");
            }
        }
        for s in self.solos.iter().flatten() {
            if !valid(s.span) || s.point.is_some_and(|p| !point_valid(p)) {
                return Err("invalid individual gesture");
            }
        }
        if let Some(p) = self.pair {
            if self.solos != [None; 2]
                || !valid(p.span)
                || !(p.kind == Kind::HighFive || p.kind.celebration())
                || p.touch.is_some() != (p.playing && p.kind == Kind::HighFive)
                || p.touch.is_some_and(|t| {
                    !point_valid(t.point)
                        || !unit(t.normal)
                        || !unit(t.up)
                        || t.normal.cross(t.up).length_squared() < 1e-6
                })
            {
                return Err("invalid paired gesture");
            }
        }
        Ok(())
    }

    pub fn involved(self, actor: Actor) -> Option<Window> {
        self.pair
            .map(|p| p.span)
            .or_else(|| self.solos[actor.index()].map(|s| s.span))
    }
}
