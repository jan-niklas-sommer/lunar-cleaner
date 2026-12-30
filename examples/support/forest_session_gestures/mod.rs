//! Optional two-person field notes on the native Forest session. The normal
//! input, remote avatar, camera, tool, swim and audio owners keep their leases.
use super::*;
use crate::global_world_time::WORLD_TICK_HZ;
use crate::transport::{
    SessionBinding,
    gesture_wire::{Action, Actor, Command as Intent, Kind, Reason, Snapshot},
};
use authority::{Authority, Frame, motion, settings::Rules};
use bevy::ecs::system::SystemState;
use std::time::Instant;

#[path = "../../../src/forest_planet/coop_gestures/authority.rs"]
mod authority;
mod display;
mod fieldbook;
#[path = "../../../src/forest_planet/coop_gestures/ik.rs"]
mod ik;
#[path = "../../../src/forest_planet/coop_gestures/joints.rs"]
mod joints;
mod posing;
mod scene;
pub(super) use ik::Chain;
pub(super) use joints::Joints;

type ContactState = SystemState<(SceneContactQuery<'static, 'static>, scene::ChangedObstacles)>;

#[derive(Resource, Default)]
struct Gestures {
    settings: Option<Result<Rules, String>>,
    party: Option<Party>,
    applied: joints::Applied,
}

struct Party {
    binding: SessionBinding,
    generation: Option<u64>,
    me: Actor,
    host: Option<Authority>,
    read: Snapshot,
    sent: u64,
    sequence: u64,
    greeting: bool,
    handshake: Handshake,
    interrupt: bool,
    requested: bool,
    suppressed: Option<u64>,
    enabled: bool,
    phase: f64,
    previous_clock: Option<u64>,
    story: Option<(u64, DVec3, crate::preview_story::StoryHud)>,
    grips_loaded: bool,
    sound: display::Sounds,
}

// Optional V8 replies can be dropped on a full receiver. Use the existing
// subscription interval for a bounded hello to older peers. After that only
// answer explicit Ready retries. Never retry a gesture or a consent.
#[derive(Default)]
struct Handshake {
    last: Option<Instant>,
    hellos: u8,
}

impl Handshake {
    fn due(&self, now: Instant) -> bool {
        self.last.is_none_or(|t| {
            now.saturating_duration_since(t) >= preview_coop::ACTION_SUBSCRIBE_INTERVAL
        })
    }

    fn repeat_hello(&self, now: Instant) -> bool {
        self.hellos < 3 && self.due(now)
    }
}

impl Party {
    fn new(binding: SessionBinding, me: Actor, rules: Rules) -> Self {
        Self {
            binding,
            generation: None,
            me,
            host: (me == Actor::Host).then(|| Authority::new(binding, rules)),
            read: Snapshot::welcome(),
            sent: 0,
            sequence: 0,
            greeting: false,
            handshake: default(),
            interrupt: false,
            requested: false,
            suppressed: None,
            enabled: false,
            phase: 0.,
            previous_clock: None,
            story: None,
            grips_loaded: false,
            sound: default(),
        }
    }

    fn send(&mut self, play: &NativeSessionPlay, action: Action) -> bool {
        let Some(sequence) = self.sequence.checked_add(1) else {
            return false;
        };
        let command = Intent { sequence, action };
        if !play.bridge.send_gesture_command(self.binding, command) {
            return false;
        }
        self.sequence = sequence;
        true
    }

    fn guest_read(&mut self, play: &mut NativeSessionPlay) {
        if let Some(snapshot) = play.bridge.take_gesture_snapshot(self.binding) {
            if snapshot.ready && snapshot.revision > self.read.revision {
                let previous = self.read.revision;
                self.read = snapshot;
                self.greeting = false;
                if self.read.involved(self.me).is_some()
                    || self.read.markers[self.me.index()].is_some_and(|m| m.span.id > previous)
                    || self.read.note.is_some_and(|n| n.to == Some(self.me))
                {
                    self.requested = false;
                }
            } else if !snapshot.ready && !self.read.ready {
                self.greeting = true;
            }
        }
        if self.greeting && self.handshake.due(Instant::now()) && self.send(play, Action::Ready) {
            self.handshake.last = Some(Instant::now());
        }
    }

    fn observe_generation(&mut self, current: Option<u64>) -> bool {
        let changed = self.generation.is_some() && self.generation != current;
        self.generation = current;
        if changed {
            self.sent = 0;
            self.handshake = default();
        }
        changed
    }

    // Only the confirmed clock or a newer Host event determines lifetime.
    // Interpolate the guest between time updates, never through an entire
    // lost pose lease or a pause. Never let a sparse event rewind the motion.
    fn time(&mut self, clock: crate::global_world_time::WorldTimeSnapshot, dt: f64) {
        let at =
            (clock.phase_tick as f64 + f64::from_bits(clock.carry_bits)).max(self.read.tick as f64);
        if self.me == Actor::Guest && self.previous_clock == Some(clock.confirmed_frame) {
            self.phase = (self.phase + dt * f64::from(WORLD_TICK_HZ))
                .max(at)
                .min(at + f64::from(WORLD_TICK_HZ) * 0.1);
        } else {
            self.phase = self.phase.max(at);
        }
        self.previous_clock = Some(clock.confirmed_frame);
    }

    fn host_apply(
        &mut self,
        w: &World,
        play: &mut NativeSessionPlay,
        query: &mut ContactState,
        frame: Frame,
        local: Option<Action>,
        reach: f64,
    ) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        host.advance(frame);
        if host.read().pair.is_some_and(|p| p.playing) {
            let mut scene = scene::Contacts {
                world: w,
                play,
                query,
                reach,
            };
            if scene.obstacles_changed() {
                host.recheck_path(frame, &mut scene);
            }
        }
        host.ground_progress(|dir| play.bridge.surface()?.frost_at(dir));
        if let Some(s) = play.bridge.story()
            && let Some(p) =
                frame.people[Actor::Host.index()].and_then(|p| p.body.foot.try_normalize())
        {
            // The complete story read counts every village. Revisit it only
            // after a real source change. Walking alone changes just locality.
            let source = s.last_source_sequence();
            if let Some((seq, direction, current)) = &mut self.story
                && *seq == source
                && current.world == s.world()
            {
                if *direction != p {
                    current.nearby = s.village_at(p);
                    *direction = p;
                }
            } else {
                let current = s.hud(p);
                if let Some(kind) = self
                    .story
                    .and_then(|(_, _, before)| milestone(before, current))
                {
                    host.occasion(kind);
                }
                self.story = Some((source, p, current));
            }
        }
        let now = Instant::now();
        let mut refresh = false;
        while let Some(cmd) = play.bridge.take_gesture_command(self.binding) {
            refresh |= cmd.action == Action::Ready && host.read().ready;
            host.command(
                self.binding,
                Actor::Guest,
                cmd,
                frame,
                &mut scene::Contacts {
                    world: w,
                    play,
                    query,
                    reach,
                },
            );
        }
        if let Some(action) = local {
            self.sequence += 1;
            host.command(
                self.binding,
                Actor::Host,
                Intent {
                    sequence: self.sequence,
                    action,
                },
                frame,
                &mut scene::Contacts {
                    world: w,
                    play,
                    query,
                    reach,
                },
            );
        }
        self.read = host.read();
        let retry = if self.read.ready {
            refresh && self.handshake.due(now)
        } else {
            self.handshake.repeat_hello(now)
        };
        if (self.sent != self.read.revision || retry)
            && play.bridge.publish_gestures(self.binding, self.read)
        {
            if !self.read.ready {
                self.handshake.hellos += 1;
            }
            if !self.read.ready || self.sent <= 1 || retry {
                self.handshake.last = Some(now);
            }
            self.sent = self.read.revision;
        }
    }

    fn run(
        &mut self,
        w: &mut World,
        play: &mut NativeSessionPlay,
        query: &mut ContactState,
        hud: &crate::global_session_controls::SessionHud,
        rules: Rules,
    ) {
        let reset = self.observe_generation(play.bridge.gesture_generation(self.binding));
        if self.me == Actor::Guest {
            self.guest_read(play);
        }
        let clock = play.bridge.confirmed_world_time();
        let (input, still) = scene::input(play);
        self.enabled = !reset
            && self.generation.is_some()
            && input
            && scene::on_foot(w, play)
            && clock.is_some()
            && hud.confirmed_local_pose.is_some();
        let mut people = scene::people(w, play, hud, self.binding, self.me);
        if reset || self.generation.is_none() {
            // End both solos and any pair even if the same binding was
            // already re-granted by the time the Host finished its poll.
            people = [None; 2];
        } else if !self.enabled {
            people[self.me.index()] = None;
        } else if !still && let Some(local) = people[self.me.index()].as_mut() {
            local.free_hands = false;
        }
        let free = people[self.me.index()].is_some_and(|p| p.free_hands);
        if let Some(clock) = clock {
            self.time(clock, w.resource::<Time>().delta_secs_f64());
        }
        let tick = clock
            .map_or(self.read.tick, |c| c.phase_tick)
            .max(self.read.tick);
        let frame = Frame {
            tick,
            people,
            min_visible_m: native_swim::INSIDE_PARTNER_M,
        };

        // Use the last actually shown token. A simultaneous remote request
        // cannot turn the local acceptance of an earlier note into consent.
        // The guest can preview the shared rig clearance. The configurable
        // maximum distance is decided by the actual Host only.
        let range = if self.me == Actor::Host {
            rules.bewegung.interaktion_m
        } else {
            f64::INFINITY
        };
        let mut action = display::input(w, play, self, hud, frame, range);
        if self.me == Actor::Guest {
            let id = self.read.involved(self.me).map(|s| s.id);
            if !free && (self.requested || id.is_some() && id != self.suppressed) {
                self.interrupt = true;
                self.requested = false;
                self.suppressed = id;
            }
            if self.interrupt {
                if self.send(play, Action::Interrupt) {
                    self.interrupt = false;
                }
            } else if let Some(a) = action {
                if self.send(play, a) {
                    if matches!(
                        a,
                        Action::Accept(_)
                            | Action::Send(
                                Kind::HighFive
                                    | Kind::Cheer
                                    | Kind::Wave
                                    | Kind::Village
                                    | Kind::Discovery
                                    | Kind::Help
                                    | Kind::Find
                            )
                    ) {
                        self.requested = free;
                    }
                    if matches!(a, Action::Cancel(_) | Action::Decline(_)) {
                        self.suppressed = id;
                    }
                } else if matches!(a, Action::Cancel(_) | Action::Decline(_)) {
                    self.suppressed = id;
                    self.interrupt = true;
                } else {
                    display::unavailable(w);
                }
            }
        } else {
            if !free && self.read.involved(self.me).is_some() {
                action = Some(Action::Interrupt);
            }
            self.host_apply(w, play, query, frame, action, rules.waldgesten.zielweite_m);
        }
        self.sound.notice(w, self.read, self.me, self.enabled, tick);
    }
}

fn milestone(
    before: crate::preview_story::StoryHud,
    now: crate::preview_story::StoryHud,
) -> Option<Kind> {
    if before.world != now.world {
        return None;
    }
    if now.villages_restored > before.villages_restored {
        return Some(Kind::Village);
    }
    let lights = before.nearby.zip(now.nearby).is_some_and(|(a, b)| {
        a.progress.id == b.progress.id
            && ((!a.warm_lights && b.warm_lights) || (!a.habitable && b.habitable))
    });
    (lights || (!before.planet_restored && now.planet_restored)).then_some(Kind::Cheer)
}

fn step(w: &mut World, query: &mut ContactState) {
    if !w.contains_resource::<NativeSessionPlay>() {
        clear(w);
        return;
    }
    w.resource_scope(|w, mut state: Mut<Gestures>| {
        w.resource_scope(|w, mut play: Mut<NativeSessionPlay>| {
            let hud = (play.bridge.role() != SessionRole::Solo
                && !play.bridge.local_split_selected())
            .then(|| play.controls.hud(&play.bridge).ok())
            .flatten();
            let Some((hud, (binding, me))) = hud
                .as_ref()
                .and_then(|h| Some((h, scene::identity(&play, h)?)))
            else {
                if state.party.take().is_some() {
                    display::clear(w);
                }
                return;
            };
            let Ok(rules) = *state.settings.get_or_insert_with(|| {
                Rules::load(&play.root).inspect_err(|err| error!("Feldpost: {err}"))
            }) else {
                return;
            };
            if state
                .party
                .as_ref()
                .is_none_or(|p| p.binding != binding || p.me != me)
            {
                display::clear(w);
                state.party = Some(Party::new(binding, me, rules));
            }
            if let Some(p) = state.party.as_mut() {
                p.run(w, &mut play, query, hud, rules);
            }
        });
    });
}

pub(super) fn restore_previous(w: &mut World) {
    if w.contains_resource::<Gestures>() {
        w.resource_scope(|w, mut s: Mut<Gestures>| s.applied.restore(w));
    }
}

pub(super) fn clear(w: &mut World) {
    if !w.contains_resource::<Gestures>() {
        return;
    }
    restore_previous(w);
    display::clear(w);
    let mut state = w.resource_mut::<Gestures>();
    if let Some(p) = state.party.as_mut() {
        p.enabled = false;
    }
    if !w.contains_resource::<NativeSessionPlay>() {
        w.resource_mut::<Gestures>().party = None;
    }
}

pub(super) fn install(app: &mut App) {
    if !app
        .world()
        .contains_resource::<native_book::NativeBookController>()
    {
        return;
    }
    app.init_resource::<Gestures>()
        .add_systems(
            Update,
            step.after(crate::native_session_input)
                .before(crate::native_session_dispatch),
        )
        .add_systems(
            Update,
            posing::present
                .after(held_tools::present)
                .after(native_swim::present),
        );
    fieldbook::install(app);
}

#[cfg(test)]
mod review;
#[cfg(test)]
mod review_hud;
#[cfg(test)]
mod tests;
