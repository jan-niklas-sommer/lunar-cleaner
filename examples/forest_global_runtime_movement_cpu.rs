//! Actual shared solo/session movement contract, CPU only.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
#[path = "../src/forest_planet/global_vegetation_caps.rs"]
mod global_vegetation_caps;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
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
            swim: None,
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

#[cfg(test)]
mod mixed_dispatch_tests {
    use super::*;
    use bevy::{
        app::TaskPoolPlugin,
        asset::{AssetPlugin, RenderAssetUsages},
        ecs::system::SystemState,
        gltf::gltf,
        math::DVec3,
        mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
        prelude::*,
        world_serialization::WorldAsset,
    };
    use global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorFrostSlot, DecorMaterials, DecorScene,
        GlobalDecorRender,
    };
    use global_decor_stream::{DecorAnchor, DecorDelta, DecorId, DecorLod, DecorResident};
    use global_gameplay_runtime::{
        DispatchedRuntimeTick, GlobalGameplayRuntime as Runtime, RuntimeHeatAim, RuntimeInput,
        RuntimeResolvedTarget, RuntimeRoutedPulse,
    };
    use global_movement::{MovementInput, MovementSettings};
    use global_object_frost::{ObjectSurface, *};
    use global_object_heat::*;
    use global_vegetation_caps::GlobalVegetationCaps;
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_economy::ForestEconomy;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_snow_coverage::SnowCoverageMode;
    use preview_streaming_mesh::LocalFrame;
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use std::path::PathBuf;
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    fn assets() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("assets"))
    }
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
            max_dt_s: 0.20,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.10,
            max_pitch_rad: 1.35,
            swim: None,
        }
    }
    fn root_global(world: &mut World, root: Entity, frame: LocalFrame) -> GlobalTransform {
        let pose = *world.get::<DecorBodyPose>(root).unwrap();
        let g = GlobalTransform::from(pose.transform(frame));
        world
            .entity_mut(root)
            .insert((g, InheritedVisibility::VISIBLE));
        g
    }
    fn install_actual_scene(
        world: &mut World,
        root: Entity,
        lod: DecorLod,
        frame: LocalFrame,
        frost_shell: bool,
    ) -> (Entity, Vec<Entity>, usize) {
        let slot = world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .find(|&e| {
                if frost_shell {
                    world.get::<DecorFrostSlot>(e).is_some()
                } else {
                    world.get::<DecorBaseSlot>(e).is_some()
                }
            })
            .unwrap();
        let scene = world
            .get::<Children>(slot)
            .unwrap()
            .iter()
            .find(|&e| world.get::<DecorScene>(e).is_some_and(|s| s.lod == lod))
            .unwrap();
        let path = world.get::<Name>(scene).unwrap().as_str().to_owned();
        let data = gltf::Gltf::open(assets().join(&path)).unwrap();
        let global = root_global(world, root, frame);
        world.entity_mut(root).insert(DecorCurrentLod(lod));
        world
            .entity_mut(slot)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        world
            .entity_mut(scene)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        let mut count = 0;
        let mut entities = Vec::new();
        for node in data.nodes() {
            let Some(mesh) = node.mesh() else {
                continue;
            };
            let parent_of = |child| {
                data.nodes()
                    .find(|n| n.children().any(|c| c.index() == child))
            };
            let mut mat = Mat4::from_cols_array_2d(&node.transform().matrix());
            let mut ni = node.index();
            while let Some(parent) = parent_of(ni) {
                mat = Mat4::from_cols_array_2d(&parent.transform().matrix()) * mat;
                ni = parent.index();
            }
            let tr = Transform::from_matrix(mat);
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                };
                let r = primitive.reader(|_| data.blob.as_deref());
                let Some(pos) = r.read_positions().map(|p| p.collect::<Vec<_>>()) else {
                    continue;
                };
                count += pos.len();
                let indices = r
                    .read_indices()
                    .map(|i| i.into_u32().collect())
                    .unwrap_or_else(|| (0..pos.len() as u32).collect());
                let mut m = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::MAIN_WORLD,
                );
                m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
                m.insert_indices(Indices::U32(indices));
                let handle = world.resource_mut::<Assets<Mesh>>().add(m);
                let e = world
                    .spawn((
                        Mesh3d(handle),
                        Name::new(node.name().unwrap_or("actual node").to_owned()),
                        tr,
                        global.mul_transform(tr),
                        Visibility::Inherited,
                        InheritedVisibility::VISIBLE,
                        ChildOf(scene),
                        SceneContactTag::SolidBlocker,
                    ))
                    .id();
                if frost_shell {
                    let tag = frost_contact_tag(world, e, SnowCoverageMode::Opaque)
                        .unwrap()
                        .unwrap();
                    world.entity_mut(e).insert(tag);
                }
                entities.push(e);
            }
        }
        println!(
            "E278_ACTUAL_SCENE {path} vertices={count} primitives={}",
            entities.len()
        );
        assert!(count > 100);
        (scene, entities, count)
    }
    fn body(frame: LocalFrame, a: RuntimeHeatAim) -> BodyHeatAim {
        BodyHeatAim {
            frame,
            origin: a.camera.origin_body,
            forward: a.camera.forward,
            eye_height_m: a.floor_eye_height_m(),
        }
    }
    /// Real root-callable glue: no offer/receipt or mark state created here, only
    /// map shared dispatcher result to the common runtime's generic interface.
    fn drive(
        runtime: &mut Runtime,
        world: &mut World,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frame: LocalFrame,
        frost: &mut FrostSurface,
        eco: &mut ForestEconomy,
        marks: &mut GlobalObjectMarks,
        input: RuntimeInput,
        dt: f64,
        observer: &mut Vec<f64>,
    ) -> Result<DispatchedRuntimeTick<HeatTarget, ObjectMarkResult>, String> {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let scene = state.get(world).unwrap();
        runtime.tick_dispatched(
            terrain,
            support,
            frost,
            eco,
            input,
            dt,
            |_, _| false,
            |f, e, a| {
                let target = resolve_heat_target(
                    world,
                    &scene,
                    terrain,
                    f,
                    e.selected(),
                    body(frame, a),
                    a.snow_depth_m,
                )
                .map_err(|e| format!("{e:?}"))?;
                let ground_contact = match target {
                    HeatTarget::Ground(g) | HeatTarget::ExposedGround(g) => Some(g),
                    _ => None,
                };
                Ok(RuntimeResolvedTarget {
                    target,
                    eligible: target.eligible(),
                    ground_contact,
                })
            },
            |f, e, a, p| {
                let result = dispatch_consumed_pulse(
                    world,
                    &scene,
                    terrain,
                    f,
                    e,
                    marks,
                    body(frame, a),
                    a.snow_depth_m,
                    p,
                )
                .map_err(|e| format!("{e:?}"))?;
                Ok(match result {
                    PulseOutcome::Ground(r) => RuntimeRoutedPulse::Ground(r),
                    PulseOutcome::Object(r) => RuntimeRoutedPulse::Object(r),
                    PulseOutcome::NoChange(t) => RuntimeRoutedPulse::NoChange(t),
                })
            },
            |after, r| {
                assert!(after.thawed_area_m2() + 1e-10 >= r.delta.newly_thawed_m2);
                observer.push(r.delta.newly_thawed_m2)
            },
        )
    }
    fn triangle_sites(world: &World, entities: &[Entity], frame: LocalFrame) -> Vec<DVec3> {
        let mut result = Vec::new();
        for &e in entities {
            let g = world.get::<GlobalTransform>(e).unwrap();
            let mesh = world
                .resource::<Assets<Mesh>>()
                .get(&world.get::<Mesh3d>(e).unwrap().0)
                .unwrap();
            let VertexAttributeValues::Float32x3(p) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                continue;
            };
            let indices = mesh.indices().unwrap().iter().collect::<Vec<_>>();
            let stride = (indices.len() / 3 / 18).max(1);
            for tri in indices.chunks_exact(3).step_by(stride).take(18) {
                let a = Vec3::from_array(p[tri[0]]);
                let b = Vec3::from_array(p[tri[1]]);
                let c = Vec3::from_array(p[tri[2]]);
                let q = g.transform_point((a + b + c) / 3.);
                result.push(frame.local_to_body(q.as_dvec3()));
            }
        }
        result
    }
    /// Search actual supported nearby standing camera poses, not an invented
    /// airborne aim or caller-provided hit. Resolve actual shared first hit.
    fn standing_target(
        world: &mut World,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        frame: LocalFrame,
        frost: &FrostSurface,
        eco: &ForestEconomy,
        id: DecorId,
        sites: &[DVec3],
    ) -> Runtime {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let scene = state.get(world).unwrap();
        for &p in sites {
            let radial = p.normalize();
            let base = LocalFrame::from_radial(p, radial).unwrap();
            let x = base.local_to_body(DVec3::X) - p;
            let z = base.local_to_body(DVec3::Z) - p;
            for d in [3., 5., 7.] {
                for i in 0..8 {
                    let angle = i as f64 * std::f64::consts::TAU / 8.;
                    let tangent = x * angle.cos() + z * angle.sin();
                    let q = (radial + tangent * d / 2000.).normalize();
                    let Some(foot) = support.walkable_ground(terrain, q) else {
                        continue;
                    };
                    if support.blocked(foot) {
                        continue;
                    }
                    let eye = foot + q * 1.68;
                    let forward = (p - eye).normalize();
                    let pitch = forward.dot(q).asin();
                    if pitch.abs() > 1.35 {
                        continue;
                    }
                    let Some(heading) = (forward - q * forward.dot(q)).try_normalize() else {
                        continue;
                    };
                    let Ok(r) = Runtime::new(terrain, support, q, heading, pitch, settings(), 0.15)
                    else {
                        continue;
                    };
                    let camera = r.camera();
                    let aim = BodyHeatAim {
                        frame,
                        origin: camera.origin_body,
                        forward: camera.forward,
                        eye_height_m: 0.,
                    };
                    if let Ok(HeatTarget::Object(hit)) = resolve_heat_target(
                        world,
                        &scene,
                        terrain,
                        frost,
                        eco.selected(),
                        aim,
                        0.15,
                    ) {
                        if hit.site.id == id {
                            return r;
                        }
                    }
                }
            }
        }
        panic!("no real reachable object camera for {id:?}");
    }
    #[test]
    fn actual_shared_runtime_routes_roof_tree_and_moving_ground_without_second_ledger() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let village = place_village(&layout, &t, home.id).unwrap();
        let mut support = WorldSupport::default();
        support.load_for_layout(&t, &layout, &village).unwrap();
        let b = village
            .buildings
            .iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap()
            .clone();
        let building = DecorResident {
            anchor: DecorAnchor::Building(b),
            lod: DecorLod::Lod0,
        };
        let cross = home.direction.cross(home.access_heading).normalize();
        let mut plant = None;
        for dx in [-0.08, -0.04, 0., 0.04, 0.08] {
            for dy in [-0.08, -0.04, 0., 0.04, 0.08] {
                let q = (home.direction + home.access_heading * dx + cross * dy).normalize();
                for a in layout.vegetation_for_cell(&t, layout.cell_for(q).unwrap()) {
                    if matches!(a.kind, VegetationKind::Birch | VegetationKind::Conifer)
                        && plant.is_none()
                    {
                        plant = Some(a);
                    }
                }
            }
        }
        let tree = DecorResident {
            anchor: DecorAnchor::Vegetation(plant.unwrap()),
            lod: DecorLod::Lod0,
        };
        let tree_id = tree.id();
        let roof_id = building.id();
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: assets().to_string_lossy().into_owned(),
                ..default()
            },
        ));
        app.init_asset::<WorldAsset>().init_asset::<Mesh>();
        let mats = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut render = GlobalDecorRender::default();
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: vec![building, tree],
                    ..default()
                },
                &support,
                &t,
                frame,
                &mats,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        let root = render.root(roof_id).unwrap();
        let _ = install_actual_scene(app.world_mut(), root, DecorLod::Lod0, frame, false);
        let (_, roof_nodes, _) =
            install_actual_scene(app.world_mut(), root, DecorLod::Lod0, frame, true);
        let roof_nodes = roof_nodes
            .into_iter()
            .filter(|&e| {
                app.world()
                    .get::<Name>(e)
                    .is_some_and(|n| n.as_str().starts_with("Frost_Dach"))
            })
            .collect::<Vec<_>>();
        assert!(!roof_nodes.is_empty());
        let tr = render.root(tree_id).unwrap();
        let _ = install_actual_scene(app.world_mut(), tr, DecorLod::Lod0, frame, false);
        let mut marks = GlobalObjectMarks::default();
        let mut caps = GlobalVegetationCaps::default();
        let mat = Handle::<StandardMaterial>::default();
        caps.sync(
            app.world_mut(),
            frame,
            &marks,
            home.ground_position,
            0.,
            &mat,
        );
        let cap = caps.entity(tree_id).unwrap();
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut eco = ForestEconomy::load(&assets(), true).unwrap();
        assert!(eco.purchase(8).unwrap());
        assert!(eco.select(8));
        let wallet = eco.balance();
        let initial = frost.snapshot();
        let mut observer = Vec::new();
        let hold = RuntimeInput {
            heat_held: true,
            ..Default::default()
        };
        for (id, entities) in [(roof_id, roof_nodes), (tree_id, vec![cap])] {
            let sites = triangle_sites(app.world(), &entities, frame);
            let mut runtime = standing_target(
                app.world_mut(),
                &t,
                &support,
                frame,
                &frost,
                &eco,
                id,
                &sites,
            );
            let mut changed = 0usize;
            let mut consumed = 0usize;
            let before = marks.revision();
            let mut hit = None;
            // Same accepted stance; real continuous cadence consumes four-ish
            // pulses per .2 s, growing only a visual mark until its limit.
            for _ in 0..7 {
                let result = drive(
                    &mut runtime,
                    app.world_mut(),
                    &t,
                    &support,
                    frame,
                    &mut frost,
                    &mut eco,
                    &mut marks,
                    hold,
                    0.2,
                    &mut observer,
                )
                .unwrap();
                assert!(
                    result.runtime.heat.rejected.is_none(),
                    "{:?}",
                    result.runtime.heat.rejected
                );
                assert!(result.runtime.heat.receipts.is_empty());
                assert_eq!(result.consumed_pulses, result.object_outcomes.len());
                consumed += result.consumed_pulses;
                for o in result.object_outcomes {
                    if let ObjectContactOutcome::Object(h) = o.outcome {
                        assert_eq!(h.site.id, id);
                        hit = Some(h);
                    }
                    if o.changed {
                        changed += 1;
                    }
                }
            }
            assert!(
                consumed >= 20 && changed > 0 && changed < consumed,
                "{consumed} {changed}"
            );
            assert_eq!(marks.revision() - before, changed as u64);
            assert_eq!(eco.area(), 0.);
            assert_eq!(eco.balance(), wallet);
            assert_eq!(frost.snapshot(), initial);
            assert!(observer.is_empty());
            let hit = hit.unwrap();
            println!(
                "E278_RUNTIME_OBJECT id={id:?} surface={:?} hit_m={:.6} consumed={consumed} changed={changed} zero_paid=true",
                hit.site.surface, hit.distance_m
            );
            let snapshot = marks.snapshot();
            let repeat = drive(
                &mut runtime,
                app.world_mut(),
                &t,
                &support,
                frame,
                &mut frost,
                &mut eco,
                &mut marks,
                hold,
                0.2,
                &mut observer,
            )
            .unwrap();
            assert!(repeat.consumed_pulses > 0);
            assert!(repeat.object_outcomes.iter().all(|o| !o.changed));
            assert_eq!(marks.snapshot(), snapshot);
        }
        // Actual same authority switches to starting Hauch, standing downward
        // on dry terrain along the home road. Moving dt samples post-step poses.
        assert!(eco.select(0));
        let q = (home.direction + home.access_heading * 0.015).normalize();
        let heading = (home.access_heading - q * home.access_heading.dot(q)).normalize();
        let mut runtime = Runtime::new(&t, &support, q, heading, -1.30, settings(), 0.15).unwrap();
        let marks_before = marks.snapshot();
        let mut paid = 0.;
        let mut travelled = 0.;
        let input = RuntimeInput {
            heat_held: true,
            movement: MovementInput {
                forward: 0.3,
                ..Default::default()
            },
            ..Default::default()
        };
        for dt in [0.2, 0.1, 0.2, 0.2, 0.1, 0.2, 0.2] {
            let r = drive(
                &mut runtime,
                app.world_mut(),
                &t,
                &support,
                frame,
                &mut frost,
                &mut eco,
                &mut marks,
                input,
                dt,
                &mut observer,
            )
            .unwrap();
            assert!(
                r.runtime.heat.rejected.is_none(),
                "{:?}",
                r.runtime.heat.rejected
            );
            travelled += r.runtime.grounded_distance_m;
            for receipt in r.runtime.heat.receipts {
                assert!(receipt.contact.distance_m > 0.5);
                assert!(receipt.pulse.budget_m2 <= 0.01);
                paid += receipt.delta.newly_thawed_m2;
            }
        }
        assert!(travelled > 0.5 && paid >= 0.0099);
        assert_eq!(eco.area(), paid);
        assert_eq!(observer.iter().sum::<f64>(), paid);
        assert_eq!(marks.snapshot(), marks_before);
        assert!((frost.thawed_area_m2() - paid).abs() < 1e-10);
        // A malformed frame/Aim is a read error; consumes no new pulse, no fallback.
        let before_invalid = frost.snapshot();
        let mut state = SystemState::<SceneContactQuery>::new(app.world_mut());
        let scene = state.get(app.world()).unwrap();
        let world = app.world();
        let invalid = runtime
            .tick_dispatched::<HeatTarget, ObjectMarkResult>(
                &t,
                &support,
                &mut frost,
                &mut eco,
                hold,
                0.2,
                |_, _| false,
                |f, e, a| {
                    let mut b = body(frame, a);
                    b.forward = DVec3::NAN;
                    resolve_heat_target(world, &scene, &t, f, e.selected(), b, a.snow_depth_m)
                        .map(|target| RuntimeResolvedTarget {
                            target,
                            eligible: target.eligible(),
                            ground_contact: None,
                        })
                        .map_err(|e| format!("{e:?}"))
                },
                |_, _, _, _| panic!("malformed aim must not dispatch"),
                |_, _| panic!("malformed aim must not pay"),
            )
            .unwrap();
        assert_eq!(invalid.consumed_pulses, 0);
        assert!(invalid.runtime.heat.rejected.is_some());
        assert_eq!(frost.snapshot(), before_invalid);
        assert_eq!(eco.area(), paid);
        assert_eq!(marks.snapshot(), marks_before);
        println!(
            "E278_RUNTIME_MIXED actual_movement={travelled:.6} paid_ground={paid:.9} observer_count={} objects_unpaid=true invalid_aim_denied=true",
            observer.len()
        );
    }
}
