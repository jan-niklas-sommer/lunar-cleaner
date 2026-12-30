//! Run the actual reversible joint layer on the imported gloves. An IK target
//! alone cannot catch a back-to-back slap or an unbent first-person thumb.
use super::super::motion::{self, Body, Move};
use super::{Applied, Joints, Solved};
use bevy::{gltf::gltf, math::DVec3, prelude::*};
use std::path::PathBuf;

fn load(w: &mut World, node: gltf::Node<'_>, ids: &mut [Option<Entity>]) -> Entity {
    let pose = Transform::from_matrix(Mat4::from_cols_array_2d(&node.transform().matrix()));
    let e = w
        .spawn((Name::new(node.name().unwrap().to_owned()), pose))
        .id();
    ids[node.index()] = Some(e);
    for child in node.children() {
        let c = load(w, child, ids);
        w.entity_mut(e).add_child(c);
    }
    e
}

fn matrices(
    w: &World,
    node: gltf::Node<'_>,
    ids: &[Option<Entity>],
    parent: Mat4,
    out: &mut [Mat4],
) {
    let m = parent
        * w.get::<Transform>(ids[node.index()].unwrap())
            .unwrap()
            .to_matrix();
    out[node.index()] = m;
    for child in node.children() {
        matrices(w, child, ids, m, out);
    }
}

fn check_glove(
    asset: &str,
    actor: usize,
    pose: Solved,
    base: Transform,
    outward: Vec3,
    touching: bool,
) {
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let data = gltf::Gltf::open(root.join(format!("models/player/{asset}.glb"))).unwrap();
    let ego = asset.starts_with("hand_");
    let side = ["R", "L"][actor];
    let start = if ego {
        format!("Grip_{side}")
    } else {
        format!("Joint_Shoulder_{side}")
    };
    let arm = data.nodes().find(|n| n.name() == Some(&start)).unwrap();
    let mut w = World::new();
    let mut ids = vec![None; data.nodes().count()];
    let root = load(&mut w, arm.clone(), &mut ids);
    let initial: Vec<_> = ids
        .iter()
        .flatten()
        .map(|&e| (e, *w.get::<Transform>(e).unwrap()))
        .collect();
    let mut applied = Applied::default();
    let origin = if ego {
        applied.ego(&mut w, [root; 2], pose);
        pose.grips(base)[actor].unwrap().to_matrix()
    } else {
        let find = |name: &str| {
            data.nodes()
                .find_map(|n| ids[n.index()].filter(|_| n.name() == Some(name)))
                .unwrap()
        };
        let joints = Joints {
            shoulder: root,
            elbow: find(&format!("Joint_Elbow_{side}")),
            hand: find(&format!("Joint_Hand_{side}")),
            fingers: std::array::from_fn(|i| {
                find(&format!(
                    "Joint_Finger_{}{}",
                    1 + i / 2,
                    if i % 2 == 1 { "_Tip" } else { "" }
                ))
            }),
        };
        let head = w.spawn(Transform::IDENTITY).id();
        applied.remote(&mut w, [joints; 2], head, pose);
        base.to_matrix()
    };
    let mut world = vec![Mat4::IDENTITY; ids.len()];
    matrices(&w, arm, &ids, origin, &mut world);
    applied.restore(&mut w);
    for (e, before) in initial {
        assert_eq!(
            *w.get::<Transform>(e).unwrap(),
            before,
            "withdraw {asset} {side}"
        );
    }

    // Skin in a frame centred on the agreed contact. Include the cuffs,
    // edging, buckles and the fur on the separate first-person sleeves.
    let mut closest = f32::INFINITY;
    let mut crest = f32::NEG_INFINITY;
    let mut fabric = f32::NEG_INFINITY;
    for node in data.nodes().filter(|n| ids[n.index()].is_some()) {
        let Some(mesh) = node.mesh() else { continue };
        let skin = node.skin().map(|s| {
            let bind = s
                .reader(|_| data.blob.as_deref())
                .read_inverse_bind_matrices()
                .unwrap();
            s.joints()
                .zip(bind)
                .map(|(joint, inv)| world[joint.index()] * Mat4::from_cols_array_2d(&inv))
                .collect::<Vec<_>>()
        });
        for p in mesh.primitives() {
            let leather = p.material().name() == Some("HandLeder");
            let r = p.reader(|_| data.blob.as_deref());
            let mut joints = r.read_joints(0).map(|j| j.into_u16());
            let mut weights = r.read_weights(0).map(|w| w.into_f32());
            for v in r.read_positions().unwrap().map(Vec3::from_array) {
                let position = if let Some(bones) = &skin {
                    let j = joints.as_mut().unwrap().next().unwrap();
                    let a = weights.as_mut().unwrap().next().unwrap();
                    j.into_iter()
                        .zip(a)
                        .map(|(id, weight)| bones[id as usize].transform_point3(v) * weight)
                        .sum::<Vec3>()
                } else {
                    world[node.index()].transform_point3(v)
                };
                assert!(position.is_finite());
                let d = position.dot(outward);
                if leather {
                    closest = closest.min(position.length());
                    crest = crest.max(d);
                } else {
                    fabric = fabric.max(d);
                }
            }
        }
    }
    if touching {
        let lod = asset.contains("_lod");
        assert!(
            closest < if lod { 0.006 } else { 0.00001 },
            "{asset} {side} palm {closest}"
        );
        assert!(
            (-0.0001..=0.00001).contains(&crest),
            "{asset} {side} plane {crest}"
        );
    } else {
        assert!(
            crest.is_finite() && crest < 0.,
            "{asset} {side} early contact {crest}"
        );
    }
    assert!(
        fabric.is_finite() && fabric < -0.004,
        "{asset} {side} sleeve {fabric}"
    );
}

fn check_pair(pair: [Body; 2], phase: f32) {
    let touching = (motion::CLAP_PHASE..=motion::RELEASE).contains(&phase);
    let c = motion::plan(pair).unwrap();
    for (i, body) in pair.into_iter().enumerate() {
        let pose = motion::sample(body, i, Move::HighFive(c), phase).unwrap();
        assert!(pose.arms[1 - i].is_none());
        let solved = Solved::from_pose(pose).unwrap();
        // Same local tangent as global_swim_view and remote_player.
        let up = body.foot.normalize();
        let forward = body.heading.reject_from_normalized(up).normalize();
        let base = Transform::from_translation((body.foot - c.point).as_vec3())
            .looking_to(forward.as_vec3(), up.as_vec3());
        let outward = if i == 0 { c.normal } else { -c.normal }.as_vec3();
        let check = |asset: &str| check_glove(asset, i, solved, base, outward, touching);
        if touching {
            for (person, suffix) in [("host", ""), ("guest", "_gast")] {
                for lod in ["", "_lod1", "_lod2"] {
                    check(&format!("{person}{lod}"));
                }
                check(&format!("hand_{}{suffix}", ["r", "l"][i]));
            }
        } else {
            check(["hand_r", "hand_l_gast"][i]);
            check(["host", "guest"][i]);
        }
    }
}

#[test]
fn only_real_palm_leather_reaches_the_plane_and_cancel_restores_every_joint() {
    let pair = [
        Body {
            foot: DVec3::Y * 2000.,
            heading: DVec3::NEG_Z,
        },
        Body {
            foot: DVec3::new(0., 2000.04, -0.87),
            heading: DVec3::Z,
        },
    ];
    check_pair(pair, motion::CLAP_PHASE);
    // Include the actual joint blend from rest. Sampling just the target
    // wrist would miss fingers crossing at waist level on the way up.
    for phase in [0.06, 0.09, 0.12, 0.15, 0.18] {
        check_pair(pair, phase);
        check_pair(pair, 1. - phase);
    }
}

#[test]
fn short_oblique_wind_up_keeps_both_first_person_sleeves_clear() {
    use bevy::math::DQuat;
    let pair = [
        Body {
            foot: DVec3::Y * 2000.,
            heading: DQuat::from_rotation_y(12_f64.to_radians()) * DVec3::NEG_Z,
        },
        Body {
            foot: DVec3::new(0., 2000.05, -0.82),
            heading: DQuat::from_rotation_y(-18_f64.to_radians()) * DVec3::Z,
        },
    ];
    for phase in [0.21, 0.27, 0.335, 0.40, 0.45, 0.59, 0.685, 0.79] {
        check_pair(pair, phase);
    }
}
