//! Last cosmetic pass, after the current confirmed avatar, swimming and held tools.
use super::*;
use joints::{Applied, Solved};

fn pose(p: &Party, actor: Actor, person: authority::Standing) -> Option<Solved> {
    let span = p.read.involved(actor)?;
    if !person.free_hands || Some(span.id) == p.suppressed {
        return None;
    }
    let phase = span.phase(p.phase)?;
    let kind = if let Some(pair) = p.read.pair {
        if !pair.playing {
            return None;
        }
        match pair.kind {
            Kind::HighFive => {
                let t = pair.touch?;
                motion::Move::HighFive(motion::Contact {
                    point: t.point,
                    normal: t.normal,
                    up: t.up,
                })
            }
            Kind::Village => motion::Move::Village,
            Kind::Cheer => motion::Move::Cheer,
            Kind::Discovery => motion::Move::Discovery,
            _ => return None,
        }
    } else {
        p.read.solos[actor.index()]?
            .point
            .map_or(motion::Move::Wave, motion::Move::Point)
    };
    Solved::from_pose(motion::sample(person.body, actor.index(), kind, phase)?)
}

fn remote(w: &World, binding: SessionBinding) -> Option<([Joints; 2], Entity)> {
    let t = current(w)?;
    let resident = w.get_resource::<Presentation>()?.active?;
    if t.key != resident.key
        || t.key.session != binding.session
        || t.key.world != binding.world
        || t.key.kind.seated()
        || t.foot.is_none_or(|f| !f.grounded)
        || w.get::<AvatarRoot>(resident.root)?.key != resident.key
        || w.get::<Visibility>(resident.root) != Some(&Visibility::Inherited)
        || !same_transform(w.get::<Transform>(resident.root)?, &t.pose)
    {
        return None;
    }
    let ready = w.get::<AvatarReady>(resident.root)?;
    Some((
        ready.arms?.free_joints(w, resident.root)?,
        ready.joints[0].entity,
    ))
}

fn layer(w: &mut World, p: &mut Party, applied: &mut Applied) -> Option<()> {
    if !p.enabled
        || !p.read.ready
        || (p.grips_loaded
            && p.read.solos == [None; 2]
            && !p.read.pair.is_some_and(|pair| pair.playing))
    {
        return None;
    }
    let play = w.get_resource::<NativeSessionPlay>()?;
    let hud = play.controls.hud(&play.bridge).ok()?;
    if scene::identity(play, &hud)? != (p.binding, p.me)
        || p.generation.is_none()
        || play.bridge.gesture_generation(p.binding) != p.generation
        || !scene::on_foot(w, play)
        || play.bridge.confirmed_world_time().is_none()
    {
        return None;
    }
    let people = scene::people(w, play, &hud, p.binding, p.me);
    let me = people[p.me.index()]?;
    let own = pose(p, p.me, me);
    let peer = people[p.me.other().index()].and_then(|b| pose(p, p.me.other(), b));
    let frame = w.get_resource::<Pilot>()?.frame;
    let base = global_swim_view::body_transform(frame, me.body.foot, me.body.heading)?;
    let actor = peer.and_then(|pose| Some((remote(w, p.binding)?, pose)));
    let paired = p.read.pair.filter(|pair| pair.playing);
    if paired.is_some() && (own.is_none() || actor.is_none()) {
        return None;
    }
    // Warm up the two original grips on the first standing frame, before
    // either player makes a request. No extra avatar or controller exists.
    let grips = me
        .free_hands
        .then(|| {
            native_swim::land_grips(
                w,
                hud.role,
                p.binding.session,
                own.map_or([None; 2], |pose| pose.grips(base)),
            )
        })
        .flatten();
    p.grips_loaded = grips.is_some();
    if let Some((gloves, pose)) = grips.zip(own) {
        applied.ego(w, gloves, pose);
    }
    if let Some(((joints, head), pose)) = actor {
        applied.remote(w, joints, head, pose);
    }
    if let Some(pair) = paired.filter(|x| x.touch.is_some() && grips.is_some()) {
        p.sound.clap(w, pair.span.id, pair.span.phase(p.phase)?);
    }
    Some(())
}

pub(super) fn present(w: &mut World) {
    w.resource_scope(|w, mut s: Mut<Gestures>| {
        let Gestures { party, applied, .. } = &mut *s;
        if let Some(p) = party {
            layer(w, p, applied);
        }
    });
}
