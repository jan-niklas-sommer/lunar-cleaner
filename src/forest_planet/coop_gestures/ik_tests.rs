use super::super::motion::{Body, Move, plan, sample};
use super::Chain;
use crate::global_swim_pose::wrist;
use bevy::math::DVec3;

#[test]
fn original_chain_preserves_the_cuff_through_entry_swipe_and_release() {
    let bodies = [
        Body {
            foot: DVec3::Y * 2000.,
            heading: DVec3::NEG_Z,
        },
        Body {
            foot: DVec3::new(0., 2000.10, -0.90),
            heading: DVec3::Z,
        },
    ];
    let contact = plan(bodies).unwrap();
    for (actor, body) in bodies.into_iter().enumerate() {
        let front = body.foot + body.heading * 2.;
        for kind in [
            Move::Wave,
            Move::Point(front + DVec3::X),
            Move::Point(front - DVec3::X),
            Move::Cheer,
            Move::Village,
            Move::Discovery,
            Move::HighFive(contact),
        ] {
            for (i, side) in [1., -1.].into_iter().enumerate() {
                let chain = Chain::original(side);
                let cuff = wrist(side);
                let seam = chain.hand.translation + chain.hand.rotation * cuff;
                let neutral = [
                    chain.shoulder.rotation,
                    chain.elbow.rotation,
                    chain.hand.rotation,
                ];
                let mut last = neutral;
                for frame in 0..=240 {
                    let pose = sample(body, actor, kind, frame as f32 / 240.).unwrap();
                    let Some(hand) = pose.arms[i] else { continue };
                    let arm = chain.gesture(hand, side, pose.blend).unwrap();
                    let joints = [arm.shoulder, arm.elbow, arm.hand];
                    for (n, joint) in joints.into_iter().enumerate() {
                        assert!(joint.is_normalized());
                        // Less than six degrees per step, including the
                        // shortest-arc interpolation to and from rest.
                        assert!(
                            last[n].dot(joint).abs() > 0.99863,
                            "{kind:?}, actor {actor}, arm {i}, joint {n}, frame {frame}"
                        );
                        if frame == 0 || frame == 240 {
                            assert!(neutral[n].dot(joint).abs() > 0.99999);
                        }
                    }
                    last = joints;
                    let actual_seam = arm.hand_at + arm.hand * cuff;
                    assert!(actual_seam.distance(seam) < 0.000_002);
                    if pose.blend == 1. {
                        let grip = chain.grip(arm);
                        assert!(grip.translation.distance(hand.wrist) < 0.000_01);
                        assert!(grip.rotation.dot(hand.rotation).abs() > 0.99999);
                    }
                }
            }
        }
    }
}
