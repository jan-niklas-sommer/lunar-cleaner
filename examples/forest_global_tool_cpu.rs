//! Headless E263 globe tool + E278 contract. Loads real GLB marker metadata;
//! no native GPU or fake authored mesh/render result.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_tool_presentation.rs"]
mod global_tool_presentation;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}
#[cfg(test)]
mod globe_tool_tests {
    use super::*;
    use bevy::{gltf::gltf, math::DVec3, prelude::*};
    use global_heat::*;
    use global_tool_presentation::*;
    use preview_economy::ForestEconomy;
    use preview_streaming_mesh::LocalFrame;
    use std::path::PathBuf;
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    fn assets() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
    }
    #[test]
    fn actual_breath_and_firestick_standing_receipts_are_ground_only_and_exact() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut e = ForestEconomy::load(&assets(), true).unwrap();
        for (index, d) in [(0, DVec3::Y), (1, DVec3::X)] {
            if index > 0 {
                assert!(e.purchase(index).unwrap());
                assert!(e.select(index));
            }
            let ear = t.ground_position(d).unwrap();
            let eye = ear + d * 1.68;
            let reach = f64::from(e.selected().reach_m);
            let id = e.selected().id.clone();
            let extended = standing_ground_reach(&id, reach, 1.68, eye, -d);
            let tangent = if d == DVec3::Y { DVec3::X } else { DVec3::Y };
            assert_eq!(standing_ground_reach(&id, reach, 1.68, eye, tangent), reach);
            assert_eq!(standing_ground_reach(&id, reach, 1.68, eye, d), reach);
            assert_eq!(standing_ground_reach(&id, reach, 0.43, eye, -d), reach);
            assert_eq!(standing_ground_reach(&id, reach, 4.0, eye, -d), extended);
            assert_eq!(
                standing_ground_reach("feuerzeug", reach, 1.68, eye, -d),
                reach
            );
            assert!(
                extended > 1.68
                    && first_ground_contact(&t, &frost, 0.15, eye, -d, reach, None).is_none()
            );
            let before = frost.snapshot();
            let blocked = tick_global_heat_with_standing_receipt(
                &t,
                &mut frost,
                &mut e,
                0.15,
                1.,
                true,
                eye,
                -d,
                Some((reach + 1.53) * 0.5),
                1.68,
                |_, _| {},
            )
            .unwrap();
            assert!(blocked.receipts.is_empty());
            assert_eq!(frost.snapshot(), before);
            let out = tick_global_heat_with_standing_receipt(
                &t,
                &mut frost,
                &mut e,
                0.15,
                0.01,
                true,
                eye,
                -d,
                None,
                1.68,
                |_, _| {},
            )
            .unwrap();
            assert_eq!(out.receipts.len(), 1);
            let r = &out.receipts[0];
            assert!(r.contact.distance_m > reach && r.contact.distance_m <= extended);
            assert_eq!(r.pulse.reach_m, e.selected().reach_m);
            if index == 0 {
                assert!((r.pulse.budget_m2 - 0.01).abs() < 1e-12);
                assert!((0.0099..=0.01).contains(&r.delta.newly_thawed_m2));
            }
            assert_eq!(t.ground_position(d).unwrap(), ear);
            println!(
                "E263_STANDING {id} hit={:.6} base={reach:.6} extended={extended:.6} area={:.9}",
                r.contact.distance_m, r.delta.newly_thawed_m2
            );
            let frame = LocalFrame::from_radial(ear, d).unwrap();
            let input = ToolFrameInput {
                frame,
                eye,
                forward: -d,
                up: tangent,
                eye_height_m: 1.68,
                clearance_m: 1.53,
                controls_enabled: true,
                shop_open: false,
                driving: false,
                held: true,
                trigger: true,
                fresh_pulse: r.delta.newly_thawed_m2 > 0.,
                contact: ToolContact::Ground {
                    contact: r.contact,
                    normal: t.sample(d).unwrap().normal,
                    snow_present: true,
                },
            };
            let sample = prepare_tool_view(&e, input).unwrap();
            assert_eq!(sample.sample.id, id);
            assert!(sample.sample.pulse && sample.trigger && sample.sample.equipped);
            let Aim::Contact(point) = sample.sample.aim else {
                panic!("actual ground contact lost");
            };
            let frame2 = frame.with_origin(ear + tangent * 30.).unwrap();
            let sample2 = prepare_tool_view(
                &e,
                ToolFrameInput {
                    frame: frame2,
                    ..input
                },
            )
            .unwrap();
            let Aim::Contact(point2) = sample2.sample.aim else {
                panic!("rebased contact lost");
            };
            assert!(
                frame
                    .local_to_body(point.as_dvec3())
                    .distance(frame2.local_to_body(point2.as_dvec3()))
                    < 0.00001
            );
            assert!(
                sample2
                    .sample
                    .eye
                    .translation
                    .distance(sample.sample.eye.translation)
                    > 20.
            );
            let blocked = prepare_tool_view(
                &e,
                ToolFrameInput {
                    contact: ToolContact::Blocked {
                        surface: Some((eye - d * 0.25, d)),
                    },
                    ..input
                },
            )
            .unwrap();
            assert_eq!(blocked.sample.aim, Aim::Blocked);
            assert!(!blocked.sample.pulse);
            let far = prepare_tool_view(
                &e,
                ToolFrameInput {
                    contact: ToolContact::Object {
                        point: r.contact.point,
                        normal: d,
                        confirmed: true,
                    },
                    ..input
                },
            )
            .unwrap();
            assert_eq!(far.sample.aim, Aim::Free);
            assert!(!far.sample.pulse);
            let exposed = prepare_tool_view(
                &e,
                ToolFrameInput {
                    contact: ToolContact::Ground {
                        contact: r.contact,
                        normal: d,
                        snow_present: false,
                    },
                    ..input
                },
            )
            .unwrap();
            assert_eq!(exposed.sample.aim, Aim::Exposed);
            assert!(!exposed.sample.pulse);
            for change in [
                ToolFrameInput {
                    shop_open: true,
                    ..input
                },
                ToolFrameInput {
                    driving: true,
                    ..input
                },
                ToolFrameInput {
                    controls_enabled: false,
                    ..input
                },
            ] {
                let hidden = prepare_tool_view(&e, change).unwrap();
                assert!(!hidden.sample.equipped && !hidden.sample.pulse && !hidden.trigger);
                assert_eq!(hidden.sample.aim, Aim::Idle);
            }
            let invalid = prepare_tool_view(
                &e,
                ToolFrameInput {
                    contact: ToolContact::Unavailable,
                    ..input
                },
            )
            .unwrap();
            assert_eq!(invalid.sample.aim, Aim::Blocked);
            assert!(!invalid.sample.pulse);
        }
        assert!((e.area() - frost.thawed_area_m2()).abs() < 1e-10);
    }
    #[test]
    fn moving_radial_view_submissions_preserve_current_body_contact_and_only_fresh_pulse() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let e = ForestEconomy::load(&assets(), false).unwrap();
        let mut tracking = GlobalToolFrame::default();
        let mut view = ToolView::default();
        // Keep a true ray-to-surface geometry while walking a sequence of
        // rotating radial frames. Each input only has one authority pulse.
        let mut worst: f64 = 0.;
        for i in 0..120 {
            let a = i as f64 * 0.025 / 2000.;
            let d = DVec3::new(a.sin(), a.cos(), 0.);
            let earth = t.ground_position(d).unwrap();
            let eye = earth + d * 1.68;
            let point = earth + d * 0.15;
            let frame = LocalFrame::from_radial(earth, d).unwrap();
            let input = ToolFrameInput {
                frame,
                eye,
                forward: -d,
                up: DVec3::Z,
                eye_height_m: 1.68,
                clearance_m: 1.53,
                controls_enabled: true,
                shop_open: false,
                driving: false,
                held: true,
                trigger: i == 0,
                fresh_pulse: i == 0,
                contact: ToolContact::Ground {
                    contact: GroundContact {
                        point,
                        direction: d,
                        distance_m: eye.distance(point),
                    },
                    normal: t.sample(d).unwrap().normal,
                    snow_present: true,
                },
            };
            let s = prepare_tool_view(&e, input).unwrap();
            assert_eq!(s.trigger, i == 0);
            assert_eq!(s.sample.pulse, i == 0);
            let Aim::Contact(local) = s.sample.aim else {
                panic!("moving valid contact lost");
            };
            worst = worst.max(frame.local_to_body(local.as_dvec3()).distance(point));
            assert!(submit_tool_view(&mut tracking, &mut view, &e, input));
        }
        assert!(worst < 1e-5);
        println!("GLOBAL_TOOL_MOVING_SUBMISSIONS frames=120 max_body_error_m={worst:.9} pulses=1");
    }

    #[test]
    fn actual_selected_feuerstock_asset_and_shared_hand_rig_exist_with_authored_markers() {
        let base = assets();
        let mut e = ForestEconomy::load(&base, true).unwrap();
        assert!(e.purchase(1).unwrap());
        assert!(e.select(1));
        assert_eq!(e.selected().id, "feuerstock");
        for (path, markers) in [
            (
                format!("models/e226/{}_lod0.glb", e.selected().id),
                vec!["Grip_R", "Grip_L", "Effect", "Joint_Strike"],
            ),
            ("models/player/hand_r.glb".into(), vec!["Grip_R"]),
            ("models/player/hand_l.glb".into(), vec!["Grip_L"]),
        ] {
            let data = gltf::Gltf::open(base.join(&path)).unwrap();
            assert!(data.meshes().count() > 0);
            for name in markers {
                assert!(
                    data.nodes().any(|n| n.name() == Some(name)),
                    "{path}: {name}"
                );
            }
            println!(
                "E263_AUTHORED {path} nodes={} meshes={}",
                data.nodes().count(),
                data.meshes().count()
            );
        }
        assert!(base.join("tool_vfx").is_dir());
    }
}
