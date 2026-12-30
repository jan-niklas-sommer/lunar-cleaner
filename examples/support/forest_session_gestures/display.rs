//! Same map projection, passive fieldbook and mixer queue as the native session.
use super::*;
use crate::{
    global_map_adapter::{MapPlayerPose, point_bearing},
    global_map_ui::{LocalMapPing, partner_ping},
    global_session_audio::MenuCue,
    global_session_controls::SessionHud,
};
use fieldbook::Choice;

pub(super) fn clear(w: &mut World) {
    fieldbook::clear(w);
    partner_ping(w, None);
}

fn project(w: &mut World, point: DVec3) -> Option<Vec2> {
    let local = w
        .get_resource::<Pilot>()?
        .frame
        .body_to_local(point)
        .as_vec3();
    let mut q = w.query_filtered::<(&Camera, &GlobalTransform), With<GlobalCamera>>();
    let (camera, transform) = q.single(w).ok()?;
    camera.world_to_viewport(transform, local).ok()
}

pub(super) fn input(
    w: &mut World,
    play: &NativeSessionPlay,
    p: &Party,
    hud: &SessionHud,
    frame: Frame,
    range: f64,
) -> Option<Action> {
    let tick = p.phase.floor() as u64;
    let read = p.read;
    let me = p.me;
    let other = me.other();
    let live = |actor: Actor| read.markers[actor.index()].filter(|m| m.span.live(tick));
    let remote = live(other);
    let pin = remote
        .filter(|_| {
            p.generation.is_some()
                && play.bridge.confirmed_world_time().is_some()
                && hud.confirmed_local_pose.is_some()
        })
        .and_then(|m| LocalMapPing::partner(play.map_adapter.as_ref()?, m.point.try_normalize()?));
    partner_ping(w, pin);
    if !p.enabled || !read.ready {
        fieldbook::clear(w);
        return None;
    }
    let pair = read
        .pair
        .filter(|a| a.span.live(tick) && Some(a.span.id) != p.suppressed);
    let invite = pair.filter(|a| !a.playing && a.from == other);
    let waiting = pair.filter(|a| !a.playing && a.from == me);
    let solo =
        read.solos[me.index()].filter(|s| s.span.live(tick) && Some(s.span.id) != p.suppressed);
    let ping = remote.or_else(|| live(me)).and_then(|m| {
        let body = hud.confirmed_local_pose?;
        let foot = DVec3::from_array(body.foot_body);
        let player = MapPlayerPose::new(foot, DVec3::from_array(body.heading)).ok()?;
        let (meters, bearing) = point_bearing(
            player,
            m.point.try_normalize()?,
            w.get_resource::<WorldView>()?.terrain.radius_m(),
        );
        Some(fieldbook::Marker {
            id: m.span.id,
            kind: m.kind,
            mine: remote.is_none(),
            acknowledged: m.acknowledged,
            meters: meters as f32,
            bearing: bearing.unwrap_or_default() as f32,
            screen: project(w, m.point),
        })
    });
    let view = fieldbook::View {
        invite: invite.map(|a| a.kind),
        invite_id: invite.map(|a| a.span.id),
        own_offer: waiting.map(|a| a.kind),
        active: solo.is_some() || pair.is_some_and(|a| a.playing),
        moment: read.moment.filter(|m| m.span.live(tick)).map(|m| m.kind),
        can_gesture: frame.people[me.index()].is_some_and(|p| p.free_hands),
        // Keep the idle tab cheap. Opening it always starts on a solo,
        // a marker, or the current moment. The Host still plans on both
        // request and consent, independently of any local hint.
        gap: if fieldbook::selecting(w) || read.moment.is_some() {
            [Kind::HighFive, Kind::Cheer].map(|kind| frame.pairing(kind, range).err())
        } else {
            [None; 2]
        },
        ping,
        feedback: read
            .note
            .filter(|n| n.span.live(tick) && n.to.is_none_or(|a| a == me))
            .map(|n| n.reason),
        peer_ready: read.ready,
    };
    Some(match fieldbook::update(w, Some(view))? {
        Choice::Send(kind) => Action::Send(kind),
        Choice::Accept => Action::Accept(invite?.span.id),
        Choice::Decline => Action::Decline(invite?.span.id),
        Choice::Cancel => Action::Cancel(
            pair.map(|a| a.span.id)
                .or_else(|| solo.map(|s| s.span.id))
                .or_else(|| live(me).map(|m| m.span.id))?,
        ),
        Choice::Ack => Action::Ack(remote?.span.id),
    })
}

pub(super) fn unavailable(w: &mut World) {
    native_audio::menu_cue(w, MenuCue::Reject);
}

#[derive(Default)]
pub(super) struct Sounds {
    revision: u64,
    pub(super) contact: u64,
}
impl Sounds {
    // At most one discreet paper/wood cue per state change. Old pins in a
    // newer full snapshot have lower tokens, even after a menu/focus gap.
    fn change(&mut self, read: Snapshot, me: Actor, enabled: bool, tick: u64) -> Option<MenuCue> {
        let last = self.revision;
        if read.revision <= last {
            return None;
        }
        self.revision = read.revision;
        if !enabled || !read.ready {
            return None;
        }
        if let Some(n) = read
            .note
            .filter(|n| n.span.id > last && n.span.live(tick) && n.to.is_none_or(|a| a == me))
        {
            return Some(match n.reason {
                Reason::Acknowledged => MenuCue::Activate,
                Reason::Refused | Reason::Ended | Reason::Expired => MenuCue::Back,
                _ => MenuCue::Reject,
            });
        }
        let new = |span: crate::transport::gesture_wire::Window| span.id > last && span.live(tick);
        if let Some(m) = read.markers.into_iter().flatten().find(|m| new(m.span)) {
            return Some(match m.kind {
                Kind::Find => MenuCue::Activate,
                Kind::Help => MenuCue::Focus,
                _ => MenuCue::Back,
            });
        }
        if read.pair.is_some_and(|p| new(p.span) && !p.playing)
            || read.solos.into_iter().flatten().any(|s| new(s.span))
            || read.moment.is_some_and(|m| new(m.span))
        {
            return Some(MenuCue::Focus);
        }
        None
    }
    pub(super) fn notice(
        &mut self,
        w: &mut World,
        read: Snapshot,
        me: Actor,
        enabled: bool,
        tick: u64,
    ) {
        if let Some(cue) = self.change(read, me, enabled, tick) {
            native_audio::menu_cue(w, cue);
        }
    }
    pub(super) fn clap(&mut self, w: &mut World, id: u64, phase: f32) {
        if self.contact != id && phase >= motion::CLAP_PHASE {
            self.contact = id;
            if phase <= motion::RELEASE {
                native_audio::menu_cue(w, MenuCue::Activate);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::gesture_wire::{Marker, Note, Window};

    #[test]
    fn three_distinct_original_pcm_pings_share_one_mutable_ui_voice() {
        use crate::{
            global_session_audio::{SessionMenuAudio, SessionMenuCues},
            pcm::PcmClip,
        };
        use bevy::audio::Decodable;
        let mut clips = Assets::<PcmClip>::default();
        let bank =
            SessionMenuCues::load_originals(&crate::fixture_asset_root(), &mut clips).unwrap();
        let mut mixer = SessionMenuAudio::default();
        let mut w = World::new();
        let mut sounds = Sounds::default();
        let mut playing = w.query::<&AudioPlayer<PcmClip>>();
        let mut handles = std::collections::HashSet::new();
        for (i, kind) in [Kind::Meet, Kind::Help, Kind::Find].into_iter().enumerate() {
            let id = 3 + i as u64;
            let marker = Marker {
                kind,
                span: Window {
                    id,
                    start: 20,
                    end: 40,
                },
                point: DVec3::Y * 2000.,
                acknowledged: false,
            };
            let read = Snapshot {
                revision: id,
                tick: 20,
                ready: true,
                markers: [Some(marker), None],
                ..Snapshot::welcome()
            };
            let cue = sounds.change(read, Actor::Guest, true, 20).unwrap();
            mixer.present(&mut w.commands(), &bank, &[cue], i as f64, 1.);
            w.flush();
            let handle = &playing.single(&w).unwrap().0;
            assert!(handles.insert(handle.id()));
            let clip = clips.get(handle).unwrap();
            assert!(clip.decoder().any(|s| s.abs() > 0.001));
            assert!(sounds.change(read, Actor::Guest, true, 21).is_none());
        }
        mixer.present(&mut w.commands(), &bank, &[MenuCue::Focus], 4., 0.);
        w.flush();
        assert_eq!(playing.iter(&w).count(), 0);
    }

    #[test]
    fn one_cue_per_change_no_replay_after_focus_or_ack_no_reward_cue() {
        let mut audio = Sounds::default();
        let mut read = Snapshot {
            revision: 3,
            tick: 20,
            ready: true,
            ..Snapshot::welcome()
        };
        let span = Window {
            id: 3,
            start: 20,
            end: 40,
        };
        read.markers[0] = Some(Marker {
            span,
            kind: Kind::Help,
            point: DVec3::Y * 2000.,
            acknowledged: false,
        });
        assert_eq!(
            audio.change(read, Actor::Guest, true, 20),
            Some(MenuCue::Focus)
        );
        assert_eq!(audio.change(read, Actor::Guest, true, 21), None);
        read.revision = 4;
        assert_eq!(audio.change(read, Actor::Guest, true, 21), None);
        read.revision = 5;
        read.markers[0].as_mut().unwrap().acknowledged = true;
        read.note = Some(Note {
            span: Window { id: 5, ..span },
            to: None,
            reason: Reason::Acknowledged,
        });
        assert_eq!(
            audio.change(read, Actor::Guest, true, 22),
            Some(MenuCue::Activate)
        );
        read.revision = 6;
        read.note = Some(Note {
            span: Window { id: 6, ..span },
            to: None,
            reason: Reason::Refused,
        });
        assert_eq!(audio.change(read, Actor::Guest, false, 23), None);
        assert_eq!(audio.change(read, Actor::Guest, true, 24), None);
        read.revision = 7;
        read.note = Some(Note {
            span: Window { id: 7, ..span },
            to: Some(Actor::Host),
            reason: Reason::NoTarget,
        });
        assert_eq!(audio.change(read, Actor::Guest, true, 25), None);
        read.revision = 8;
        read.note = Some(Note {
            span: Window { id: 8, ..span },
            to: None,
            reason: Reason::Expired,
        });
        assert_eq!(audio.change(read, Actor::Guest, true, 42), None);
    }
}
