//! Actual shared solo/session movement contract, CPU only.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use global_gameplay_runtime::{
        GlobalGameplayRuntime as Runtime, MovementOnlyTick, RuntimeInput,
    };
    use global_movement::{MovementInput, MovementSettings};
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_economy::ForestEconomy;
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use std::path::PathBuf;
    use terrain::{ForestTerrain, WaterKind};
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};

    const R: f64 = 2000.;
    fn settings() -> MovementSettings {
        MovementSettings {
            walk_speed_m_s: 3.5,
            sprint_speed_m_s: 6.,
            crouch_speed_m_s: 1.5,
            stand_eye_m: 1.68,
            crouch_eye_m: 0.43,
            stand_body_m: 1.74,
            crouch_body_m: 0.65,
            gravity_m_s2: 9.81,
            jump_speed_m_s: 4.5,
            step_height_m: 0.25,
            max_dt_s: 0.2,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.1,
            max_pitch_rad: 1.35,
        }
    }
    fn tangent(q: DVec3, up: DVec3) -> DVec3 {
        (q - up * up.dot(q)).normalize()
    }
    fn arc(a: DVec3, b: DVec3) -> f64 {
        a.cross(b).length().atan2(a.dot(b)) * R
    }
    fn economy() -> ForestEconomy {
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        ForestEconomy::load(&assets, false).unwrap()
    }
    struct Pair {
        solo: Runtime,
        session: Runtime,
        frost: FrostSurface,
        eco: ForestEconomy,
    }
    impl Pair {
        fn new(t: &ForestTerrain, s: &WorldSupport, q: DVec3, h: DVec3) -> Self {
            let init = || Runtime::new(t, s, q, h, 0., settings(), 0.15).unwrap();
            Self {
                solo: init(),
                session: init(),
                frost: FrostSurface::new(R, FINE_FACE_RESOLUTION).unwrap(),
                eco: economy(),
            }
        }
        fn step(
            &mut self,
            t: &ForestTerrain,
            s: &WorldSupport,
            input: MovementInput,
            dt: f64,
            obstacle: impl Fn(DVec3, f64) -> bool,
        ) -> MovementOnlyTick {
            let before = (
                self.eco.balance(),
                self.eco.area(),
                self.eco.selected_index(),
            );
            let frost = self.frost.snapshot();
            let solo = self
                .solo
                .tick(
                    t,
                    s,
                    &mut self.frost,
                    &mut self.eco,
                    RuntimeInput {
                        movement: input,
                        ..Default::default()
                    },
                    dt,
                    &obstacle,
                    |_, _| panic!("movement must not raycast heat"),
                    |_, _| panic!("movement must not emit receipt"),
                )
                .unwrap();
            let session = self
                .session
                .step_movement_only_with_evidence(t, s, input, dt, &obstacle)
                .unwrap();
            assert_eq!(solo.movement, session.movement);
            assert_eq!(
                solo.grounded_distance_m.to_bits(),
                session.grounded_distance_m.to_bits()
            );
            assert_eq!(solo.camera, session.camera);
            assert_eq!(self.solo.movement(), self.session.movement());
            assert!(
                solo.movement_rejected.is_none()
                    && solo.heat.receipts.is_empty()
                    && solo.shop.is_none()
            );
            assert_eq!(frost, self.frost.snapshot());
            assert_eq!(
                before,
                (
                    self.eco.balance(),
                    self.eco.area(),
                    self.eco.selected_index(),
                )
            );
            session
        }
        fn walk(&mut self, t: &ForestTerrain, s: &WorldSupport, target: DVec3) -> bool {
            for _ in 0..250 {
                let m = self.session.movement();
                let q = m.direction();
                let d = arc(q, target);
                if d < 1e-5 {
                    return true;
                }
                let h = tangent(target, q);
                let heading = m.heading();
                let yaw = h.dot(heading.cross(q)).atan2(h.dot(heading));
                let step = self.step(
                    t,
                    s,
                    MovementInput {
                        forward: (d / (3.5 * 0.2)).min(1.),
                        yaw_rad: yaw,
                        ..Default::default()
                    },
                    0.2,
                    |_, _| false,
                );
                if step.movement.blocked && step.movement.advanced_m < 1e-8 {
                    return false;
                }
            }
            false
        }
    }
    #[test]
    fn actual_authored_door_roundtrip_and_wall_exact_solo_session() {
        let t = ForestTerrain::new(42, R).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut s = WorldSupport::default();
        let v = place_village(&l, &t, home.id).unwrap();
        s.load_for_layout(&t, &l, &v).unwrap();
        let b = s
            .buildings()
            .find(|b| b.model.starts_with("villages/haeuser/"))
            .unwrap();
        let route = b.route.clone();
        let interior = *route.last().unwrap();
        let mut p = Pair::new(&t, &s, route[0], tangent(route[1], route[0]));
        for &q in route.iter().skip(1) {
            assert!(p.walk(&t, &s, q));
        }
        let wall = [b.frame.right, -b.frame.right, b.frame.back, -b.frame.back]
            .into_iter()
            .find_map(|axis| {
                let h = tangent(axis, interior);
                (1..=100)
                    .map(|i| {
                        let a = i as f64 * 0.1 / R;
                        (interior * a.cos() + h * a.sin()).normalize()
                    })
                    .find(|d| {
                        t.sample(*d).is_some_and(|g| g.water == WaterKind::Dry)
                            && s.support_radius(&t, *d).is_some_and(|r| s.blocked(*d * r))
                    })
            })
            .unwrap();
        assert!(!p.walk(&t, &s, wall));
        assert!(!s.blocked(p.session.movement().foot_body()));
        assert!(p.walk(&t, &s, interior));
        for &q in route.iter().rev().skip(1) {
            assert!(p.walk(&t, &s, q));
        }
        assert!(arc(p.session.movement().direction(), route[0]) < 1e-5);
        println!(
            "MOVEMENT_SESSION_PORTAL model={} roundtrip_m={:.8} wall_blocked=true exact_pose=true",
            b.model,
            p.session.movement().distance_m()
        );
    }

    #[test]
    fn actual_terrain_stance_jump_landing_stall_and_footstep_evidence() {
        let t = ForestTerrain::new(95, R).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let s = WorldSupport::default();
        let mut p = Pair::new(&t, &s, home.direction, home.access_heading);
        let walk = p.step(
            &t,
            &s,
            MovementInput {
                forward: 1.,
                sprint: true,
                ..Default::default()
            },
            7.,
            |_, _| false,
        );
        assert!(walk.movement.advanced_m <= 1.2 + 1e-8);
        assert!((walk.movement.simulated_dt_s - 0.2).abs() < 1e-12);
        assert!(
            walk.grounded_distance_m > 0. && walk.grounded_distance_m <= walk.movement.advanced_m
        );
        let crouch = p.step(
            &t,
            &s,
            MovementInput {
                forward: 1.,
                crouch: true,
                yaw_rad: 0.2,
                pitch_rad: -0.3,
                ..Default::default()
            },
            0.1,
            |_, _| false,
        );
        assert!(p.session.movement().crouched());
        assert!(
            (crouch
                .camera
                .origin_body
                .distance(p.session.movement().foot_body())
                - 0.43)
                .abs()
                < 1e-9
        );
        let jump = p.step(
            &t,
            &s,
            MovementInput {
                forward: 1.,
                jump_pressed: true,
                ..Default::default()
            },
            0.1,
            |_, _| false,
        );
        assert!(jump.movement.jumped && jump.grounded_distance_m == 0.);
        let mut landed = false;
        for _ in 0..20 {
            let frame = p.step(
                &t,
                &s,
                MovementInput {
                    forward: 0.25,
                    ..Default::default()
                },
                0.1,
                |_, _| false,
            );
            if frame.movement.landed {
                landed = true;
                break;
            }
            assert_eq!(frame.grounded_distance_m, 0.);
        }
        assert!(landed);
        let before = *p.session.movement();
        let blocked = p.step(
            &t,
            &s,
            MovementInput {
                forward: 1.,
                ..Default::default()
            },
            0.2,
            |q, _| q.distance(before.foot_body()) > 0.1,
        );
        assert!(blocked.movement.blocked && blocked.movement.advanced_m <= 0.1 + 1e-8);
        assert!(blocked.grounded_distance_m <= 0.1 + 1e-8);
        let zero = p.step(
            &t,
            &s,
            MovementInput {
                yaw_rad: 0.1,
                ..Default::default()
            },
            0.,
            |_, _| false,
        );
        assert_eq!(zero.movement.simulated_dt_s, 0.);
        // Exact requested API delegates to evidenced path; no discrepancies.
        let mut a = Runtime::new(
            &t,
            &s,
            home.direction,
            home.access_heading,
            0.,
            settings(),
            0.15,
        )
        .unwrap();
        let mut b = Runtime::new(
            &t,
            &s,
            home.direction,
            home.access_heading,
            0.,
            settings(),
            0.15,
        )
        .unwrap();
        let input = MovementInput {
            forward: 0.5,
            crouch: true,
            ..Default::default()
        };
        assert_eq!(
            a.step_movement_only(&t, &s, input, 0.2, |_, _| false)
                .unwrap(),
            b.step_movement_only_with_evidence(&t, &s, input, 0.2, |_, _| false)
                .unwrap()
                .movement
        );
        assert_eq!(a.movement(), b.movement());
        println!(
            "MOVEMENT_SESSION_EVIDENCE walk_m={:.8} ground_m={:.8} crouch_eye_m=0.43 airborne_steps_m=0 wall_m={:.8} stall_s=0.2",
            walk.movement.advanced_m, walk.grounded_distance_m, blocked.movement.advanced_m
        );
    }

    #[test]
    fn actual_world_support_witness_uses_accepted_stance_and_native_envelope() {
        let t = ForestTerrain::new(42, R).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut s = WorldSupport::default();
        let village = place_village(&l, &t, home.id).unwrap();
        s.load_for_layout(&t, &l, &village).unwrap();
        let b = s
            .buildings()
            .find(|b| b.model.starts_with("villages/haeuser/"))
            .unwrap();
        let q = b.route[0];
        let h = tangent(b.route[1], q);
        let mut p = Pair::new(&t, &s, q, h);
        let standing = p
            .session
            .standing_ground_eye_height(&t, &s, |_, _| false)
            .unwrap();
        assert!((standing - 1.68).abs() < 1e-8);
        assert!(
            p.session
                .standing_ground_eye_height(&t, &s, |_, _| true)
                .is_none()
        );
        let crouch = p.step(
            &t,
            &s,
            MovementInput {
                crouch: true,
                ..Default::default()
            },
            0.1,
            |_, _| false,
        );
        assert!(
            (crouch
                .camera
                .origin_body
                .distance(p.session.movement().foot_body())
                - 0.43)
                .abs()
                < 1e-8
        );
        assert!(
            p.session
                .standing_ground_eye_height(&t, &s, |_, _| false)
                .is_none()
        );
        p.step(&t, &s, MovementInput::default(), 0.1, |_, _| false);
        assert!(
            p.session
                .standing_ground_eye_height(&t, &s, |_, _| false)
                .is_some()
        );
        // Authored support is bound to the exact world profile; no stand reach
        // witness for a different terrain using this actual layout.
        let foreign = ForestTerrain::new(95, R).unwrap();
        assert!(
            p.session
                .standing_ground_eye_height(&foreign, &s, |_, _| false)
                .is_none()
        );
        println!(
            "GLOBAL_RUNTIME_SUPPORT seed=42 model={} stand={standing:.6} crouch_denied=true blocked_denied=true foreign_denied=true",
            b.model
        );
    }

    #[test]
    fn invalid_inputs_fail_without_pose_mutation() {
        let t = ForestTerrain::new(237, R).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let s = WorldSupport::default();
        let mut p = Pair::new(&t, &s, home.direction, home.access_heading);
        let before = *p.session.movement();
        let foreign = ForestTerrain::new(238, R).unwrap();
        for (t, input, dt) in [
            (&t, MovementInput::default(), f64::NAN),
            (&t, MovementInput::default(), -1.),
            (
                &t,
                MovementInput {
                    pitch_rad: f64::INFINITY,
                    ..Default::default()
                },
                0.1,
            ),
            (&foreign, MovementInput::default(), 0.1),
        ] {
            assert!(
                p.session
                    .step_movement_only(t, &s, input, dt, |_, _| panic!(
                        "invalid state consulted obstacle"
                    ))
                    .is_err()
            );
            assert_eq!(*p.session.movement(), before);
        }
        assert_eq!(p.session.movement(), p.solo.movement());
        println!(
            "MOVEMENT_SESSION_INVALID unchanged_pose=true invalid_dt=true invalid_input=true foreign_terrain=true"
        );
    }
}
