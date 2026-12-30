//! E57/E208 semantics on the authoritative Forest actors and WorldTime.
//! No wallet, frost writer, input lock, avatar transform or persistent state.
#[path = "motion.rs"]
pub(crate) mod motion;
#[path = "settings.rs"]
pub(crate) mod settings;

use crate::global_world_time::WORLD_TICK_HZ;
use crate::transport::{SessionBinding, gesture_wire::*};
use bevy::math::DVec3;
use motion::{Body, Contact};
use settings::Rules;

/// None means a revoked foot lease (including stale, moving, seated or busy).
/// A standing partner with a tool can still use the marker controls.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Standing {
    pub body: Body,
    pub free_hands: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub tick: u64,
    pub people: [Option<Standing>; 2],
    pub min_visible_m: f64,
}

impl Frame {
    fn person(self, actor: Actor) -> Result<Standing, Reason> {
        let p = self.people[actor.index()].ok_or(Reason::Busy)?;
        let up = p.body.foot.try_normalize().ok_or(Reason::Busy)?;
        if !p.body.heading.is_normalized() || p.body.heading.dot(up).abs() > 1e-5 {
            return Err(Reason::Busy);
        }
        Ok(p)
    }

    fn free(self, actor: Actor) -> Result<Body, Reason> {
        let p = self.person(actor)?;
        p.free_hands.then_some(p.body).ok_or(Reason::FreeHands)
    }

    fn both(self, kind: Kind, range: f64) -> Result<[Body; 2], Reason> {
        let bodies = [self.free(Actor::Host)?, self.free(Actor::Guest)?];
        let distance = bodies[0].foot.distance(bodies[1].foot);
        // Only the planned High Five shares a contact plane. Give both
        // figures their own mitten / parka envelope on every other duet.
        let clearance = if kind == Kind::HighFive {
            self.min_visible_m
        } else {
            2. * self.min_visible_m
        };
        if distance < clearance {
            return Err(Reason::StepBack);
        }
        if !distance.is_finite() || distance > range {
            return Err(Reason::TooFar);
        }
        Ok(bodies)
    }

    /// Also used to guide the players while they line up. Only the Host
    /// checks visibility and issues an actual invitation or contact.
    pub fn pairing(self, kind: Kind, range: f64) -> Result<([Body; 2], Option<Contact>), Reason> {
        let bodies = self.both(kind, range)?;
        let contact = if kind == Kind::HighFive {
            if !motion::facing(bodies) {
                return Err(Reason::FaceEachOther);
            }
            Some(motion::plan(bodies).ok_or(Reason::TooFar)?)
        } else {
            None
        };
        Ok((bodies, contact))
    }
}

/// A real first contact, selected by the Host from the authenticated camera.
/// Help needs snow. A request to meet uses the sender's accepted feet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub point: DVec3,
    pub snow: bool,
    /// Only true for the canonical ground, never an object in front of it.
    pub ground: bool,
}

pub(crate) trait Scene {
    fn target(&mut self, actor: Actor) -> Option<Hit>;
    fn clear(&mut self, from: DVec3, to: DVec3) -> bool;
}

fn ticks(seconds: f64) -> u64 {
    (seconds * f64::from(WORLD_TICK_HZ)).ceil() as u64
}

/// Bound to one authenticated guest session. Dropped outright on disconnect.
/// The only output is a bounded visual read and no mutable gameplay reference
/// is accepted by any method.
pub(crate) struct Authority {
    binding: SessionBinding,
    rules: Rules,
    state: Snapshot,
    last: [u64; 2],
    next_signal: [u64; 2],
    baseline: [Option<Body>; 2],
    marked_ground: [bool; 2],
    now: u64,
}

impl Authority {
    pub fn new(binding: SessionBinding, rules: Rules) -> Self {
        Self {
            binding,
            rules,
            state: Snapshot::welcome(),
            last: [0; 2],
            next_signal: [0; 2],
            baseline: [None; 2],
            marked_ground: [false; 2],
            now: 0,
        }
    }

    pub fn read(&self) -> Snapshot {
        self.state
    }

    fn changed(&mut self) {
        self.state.revision += 1;
        self.state.tick = self.now;
    }

    fn window(&mut self, seconds: f64) -> Window {
        self.changed();
        Window {
            id: self.state.revision,
            start: self.now,
            end: self.now + ticks(seconds),
        }
    }

    fn note(&mut self, to: Option<Actor>, reason: Reason) {
        if self
            .state
            .note
            .is_some_and(|n| n.reason == reason && n.to == to && n.span.live(self.now))
        {
            return;
        }
        let span = self.window(self.rules.waldgesten.hinweis_s);
        self.state.note = Some(Note { span, to, reason });
    }

    pub fn occasion(&mut self, kind: Kind) {
        if self.state.ready && kind.celebration() {
            let span = self.window(self.rules.waldgesten.anlass_s);
            self.state.moment = Some(Moment { span, kind });
        }
    }

    /// The completion of a specifically marked snowy spot is an invitation
    /// to celebrate. It never writes frost or issues progress or money.
    pub fn ground_progress(&mut self, mut frost_at: impl FnMut(DVec3) -> Option<u8>) {
        let mut cleared = false;
        for i in 0..2 {
            let Some(m) = self.state.markers[i]
                .filter(|m| self.marked_ground[i] && m.kind == Kind::Help && m.span.live(self.now))
            else {
                continue;
            };
            if m.point.try_normalize().and_then(&mut frost_at) == Some(0) {
                self.marked_ground[i] = false;
                self.state.markers[i] = None;
                cleared = true;
            }
        }
        if cleared {
            self.occasion(Kind::Cheer);
        }
    }

    fn stop(&mut self, actor: Actor, reason: Option<Reason>) {
        if self.state.pair.take().is_some() {
            self.baseline = [None; 2];
        } else if self.state.solos[actor.index()].take().is_some() {
            self.baseline[actor.index()] = None;
        } else {
            return;
        }
        self.changed();
        if let Some(reason) = reason {
            self.note(None, reason);
        }
    }

    fn still(&self, frame: Frame, actor: Actor) -> bool {
        let Some(old) = self.baseline[actor.index()] else {
            return false;
        };
        let Ok(current) = frame.free(actor) else {
            return false;
        };
        current.foot.distance(old.foot) <= self.rules.waldgesten.bewegung_m
            && current.heading.dot(old.heading) >= 1. - 1e-6
    }

    /// Called even in a frame without a new action. Pausing an input owner
    /// revokes that owner's invitation and releases both arms immediately.
    pub fn advance(&mut self, frame: Frame) {
        if frame.tick < self.now {
            return;
        }
        self.now = frame.tick;
        if !self.state.ready {
            return;
        }
        if self.state.note.is_some_and(|n| !n.span.live(self.now)) {
            self.state.note = None;
            self.changed();
        }
        if self.state.moment.is_some_and(|m| !m.span.live(self.now)) {
            self.state.moment = None;
            self.changed();
        }
        for actor in Actor::BOTH {
            let i = actor.index();
            if self.state.markers[i].is_some_and(|m| !m.span.live(self.now)) {
                self.state.markers[i] = None;
                self.changed();
            }
            if self.state.solos[i].is_some_and(|s| !s.span.live(self.now))
                || self.state.solos[i].is_some() && !self.still(frame, actor)
            {
                self.stop(actor, None);
            }
        }
        if let Some(p) = self.state.pair {
            if !p.span.live(self.now) {
                self.stop(p.from, (!p.playing).then_some(Reason::Expired));
            } else if !Actor::BOTH
                .into_iter()
                .all(|actor| self.still(frame, actor))
                || frame
                    .both(p.kind, self.rules.bewegung.interaktion_m)
                    .is_err()
                || p.touch.is_some_and(|touch| !contact_possible(frame, touch))
            {
                self.stop(p.from, Some(Reason::Ended));
            }
        }
    }

    /// Commands are deduplicated before validation of their requested action,
    /// so a refused or expired request cannot become valid by replaying it.
    pub fn command(
        &mut self,
        binding: SessionBinding,
        actor: Actor,
        command: Command,
        frame: Frame,
        scene: &mut impl Scene,
    ) {
        let i = actor.index();
        if binding != self.binding
            || frame.tick != self.now
            || command.validate().is_err()
            || command.sequence <= self.last[i]
        {
            return;
        }
        self.last[i] = command.sequence;
        if command.action == Action::Ready {
            if actor == Actor::Guest && !self.state.ready {
                self.state.ready = true;
                self.changed();
            }
            return;
        }
        if !self.state.ready {
            return;
        }
        if let Err(reason) = self.apply(actor, command.action, frame, scene) {
            self.note(Some(actor), reason);
        }
    }

    fn apply(
        &mut self,
        actor: Actor,
        action: Action,
        frame: Frame,
        scene: &mut impl Scene,
    ) -> Result<(), Reason> {
        let i = actor.index();
        let other = actor.other();
        let settings = self.rules.waldgesten;
        match action {
            Action::Ready => (),
            Action::Interrupt => self.stop(actor, Some(Reason::Ended)),
            Action::Cancel(id) => {
                if self.state.involved(actor).is_some_and(|w| w.id == id) {
                    self.stop(actor, Some(Reason::Ended));
                } else if self.state.markers[i].is_some_and(|m| m.span.id == id) {
                    self.state.markers[i] = None;
                    self.changed();
                }
            }
            Action::Ack(id) => {
                let Some(mut marker) = self.state.markers[other.index()]
                    .filter(|m| m.span.id == id && !m.acknowledged)
                else {
                    return Ok(());
                };
                frame.person(actor)?;
                marker.acknowledged = true;
                // Acknowledging a request for help or a meeting point should
                // not remove the directions while the friend is on the way.
                if marker.kind == Kind::Find {
                    marker.span.end = marker.span.end.min(self.now + ticks(settings.hinweis_s));
                }
                self.state.markers[other.index()] = Some(marker);
                self.changed();
                self.note(None, Reason::Acknowledged);
                if marker.kind == Kind::Find {
                    self.occasion(Kind::Discovery);
                }
            }
            Action::Accept(id) | Action::Decline(id) => {
                let Some(mut pair) = self
                    .state
                    .pair
                    .filter(|p| p.from == other && p.span.id == id && !p.playing)
                else {
                    return Ok(());
                };
                if action == Action::Decline(id) {
                    self.stop(actor, Some(Reason::Refused));
                    return Ok(());
                }
                let touch = match self.pair_plan(frame, pair.kind, scene) {
                    Ok(t) => t,
                    Err(reason) => {
                        self.stop(actor, Some(reason));
                        return Ok(());
                    }
                };
                pair.playing = true;
                pair.touch = touch;
                // Keep the offer token. A simultaneous withdraw still wins.
                pair.span.start = self.now;
                pair.span.end = self.now
                    + ticks(if touch.is_some() {
                        settings.abklatschen_s
                    } else {
                        settings.jubel_s
                    });
                self.state.note = None;
                self.state.pair = Some(pair);
                self.changed();
            }
            Action::Send(kind) => {
                if self.now < self.next_signal[i] {
                    return Ok(());
                }
                self.next_signal[i] = self.now + ticks(settings.pause_s);
                let person = frame.person(actor)?;
                if self.state.pair.is_some() {
                    return Err(Reason::Busy);
                }
                if kind.ping() {
                    let (point, ground) = if kind == Kind::Meet {
                        (person.body.foot, false)
                    } else {
                        let hit = scene.target(actor).ok_or(Reason::NoTarget)?;
                        if !hit.point.is_finite()
                            || hit.point.length_squared() < 1.
                            || kind == Kind::Help && !hit.snow
                        {
                            return Err(Reason::NoTarget);
                        }
                        (hit.point, hit.ground)
                    };
                    self.marked_ground[i] = ground && kind == Kind::Help;
                    let span = self.window(settings.markierung_s);
                    self.state.markers[i] = Some(Marker {
                        span,
                        kind,
                        point,
                        acknowledged: false,
                    });
                    if self.state.solos[i].is_some() {
                        self.stop(actor, None);
                    }
                    if person.free_hands
                        && kind != Kind::Meet
                        && motion::sample(person.body, i, motion::Move::Point(point), 0.5).is_some()
                    {
                        self.baseline[i] = Some(person.body);
                        self.state.solos[i] = Some(Solo {
                            span: self.window(settings.zeigen_s),
                            point: Some(point),
                        });
                    }
                } else if kind == Kind::Wave {
                    if self.state.solos[i].is_some() {
                        return Err(Reason::Busy);
                    }
                    self.baseline[i] = Some(frame.free(actor)?);
                    self.state.solos[i] = Some(Solo {
                        span: self.window(settings.winken_s),
                        point: None,
                    });
                } else {
                    if self.state.solos != [None; 2] {
                        return Err(Reason::Busy);
                    }
                    if matches!(kind, Kind::Village | Kind::Discovery)
                        && !self.state.moment.is_some_and(|m| m.kind == kind)
                    {
                        return Err(Reason::Expired);
                    }
                    self.pair_plan(frame, kind, scene)?;
                    self.baseline = frame.people.map(|p| p.map(|p| p.body));
                    let span = self.window(settings.einladung_s);
                    self.state.pair = Some(Pair {
                        span,
                        from: actor,
                        kind,
                        playing: false,
                        touch: None,
                    });
                }
                self.state.note = None;
            }
        }
        Ok(())
    }

    fn pair_plan(
        &self,
        frame: Frame,
        kind: Kind,
        scene: &mut impl Scene,
    ) -> Result<Option<Touch>, Reason> {
        let (bodies, contact) = frame.pairing(kind, self.rules.bewegung.interaktion_m)?;
        let touch = contact.map(|c| Touch {
            point: c.point,
            normal: c.normal,
            up: c.up,
        });
        Self::clear_path(bodies, touch, scene)?;
        Ok(touch)
    }

    /// Event-driven recheck after a scene change, including an opening door
    /// crossing the hands. Never retarget the original agreed contact.
    pub fn recheck_path(&mut self, frame: Frame, scene: &mut impl Scene) {
        let Some(pair) = self
            .state
            .pair
            .filter(|p| p.playing && frame.tick == self.now)
        else {
            return;
        };
        let open = frame
            .both(pair.kind, self.rules.bewegung.interaktion_m)
            .and_then(|bodies| Self::clear_path(bodies, pair.touch, scene));
        if let Err(reason) = open {
            self.stop(pair.from, Some(reason));
        }
    }

    fn clear_path(
        bodies: [Body; 2],
        touch: Option<Touch>,
        scene: &mut impl Scene,
    ) -> Result<(), Reason> {
        let shoulders = bodies.map(|b| b.foot + b.foot.normalize() * 1.37);
        if !scene.clear(shoulders[0], shoulders[1]) {
            return Err(Reason::Blocked);
        }
        let Some(c) = touch else {
            return Ok(());
        };
        for (center, body) in shoulders.into_iter().zip(bodies) {
            let right = body.heading.cross(body.foot.normalize()).normalize();
            if !scene.clear(center + right * 0.28, c.point) {
                return Err(Reason::Blocked);
            }
        }
        Ok(())
    }
}

fn contact_possible(frame: Frame, t: Touch) -> bool {
    let move_kind = motion::Move::HighFive(Contact {
        point: t.point,
        normal: t.normal,
        up: t.up,
    });
    Actor::BOTH.into_iter().all(|a| {
        frame
            .free(a)
            .is_ok_and(|b| motion::sample(b, a.index(), move_kind, motion::CLAP_PHASE).is_some())
    })
}

#[cfg(test)]
#[path = "authority_tests.rs"]
mod tests;
