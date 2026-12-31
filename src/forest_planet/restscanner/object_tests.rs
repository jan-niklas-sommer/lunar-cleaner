//! CPU contact tests, using checked-in geometry and the actual Bevy picker.
//! These are isolated target scenes, not assertions about player traversal,
//! asynchronous streaming, guest transport or native renderer performance.
use super::*;
use crate::{
    global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorFrostSlot, DecorIdentity, DecorScene,
    },
    global_decor_stream::DecorLod,
    global_object_frost::{
        GlobalObjectMarks, ObjectMarkEntry, ObjectMarkSnapshot, frost_contact_tag,
    },
    global_object_heat::dispatch_consumed_pulse,
    global_vegetation_caps::GlobalVegetationCaps,
    layout::{VegetationId, VillageId},
    preview_economy::ForestEconomy,
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
    preview_world_placements::PlacementId,
    thaw::FINE_FACE_RESOLUTION,
};
use bevy::{asset::RenderAssetUsages, ecs::system::SystemState, gltf::gltf};
use std::path::Path;

const HUT: DecorId = DecorId::Building(PlacementId {
    seed: 42,
    village: VillageId(5),
    slot: 1,
});
const TREE: DecorId = DecorId::Vegetation(VegetationId(74));

struct Fixture {
    w: World,
    scene: SystemState<SceneContactQuery<'static, 'static>>,
    terrain: ForestTerrain,
    ground: FrostSurface,
    marks: GlobalObjectMarks,
    economy: ForestEconomy,
    mesh: Entity,
    aim: BodyHeatAim,
}

fn original(
    w: &mut World,
    frame: LocalFrame,
    id: DecorId,
    marks: &GlobalObjectMarks,
    lod: DecorLod,
) -> Entity {
    let (path, node_name) = match (id, lod) {
        (DecorId::Building(_), DecorLod::Lod0) => (
            "art/claude-cozy/villages/haeuser/huette_weber_frost_lod0.glb",
            "Frost_Dach_00",
        ),
        (DecorId::Building(_), DecorLod::Lod1) => (
            "art/claude-cozy/villages/haeuser/huette_weber_frost_lod1.glb",
            "Frost_Dach_00",
        ),
        (DecorId::Vegetation(_), DecorLod::Lod0) => {
            ("art/vegetation/trees/birch_a_lod0.glb", "birch_a")
        }
        _ => unreachable!(),
    };
    let glb = gltf::Gltf::open(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap();
    let node = glb.nodes().find(|n| n.name() == Some(node_name)).unwrap();
    let mut mat = Mat4::from_cols_array_2d(&node.transform().matrix());
    let mut child = node.index();
    while let Some(parent) = glb
        .nodes()
        .find(|n| n.children().any(|c| c.index() == child))
    {
        mat = Mat4::from_cols_array_2d(&parent.transform().matrix()) * mat;
        child = parent.index();
    }
    let pose = DecorBodyPose::from_frame(frame);
    let global = GlobalTransform::from(pose.transform(frame));
    let root = w
        .spawn((DecorIdentity(id), DecorCurrentLod(lod), pose, global))
        .id();
    let mut slot = w.spawn((ChildOf(root), Transform::IDENTITY));
    if matches!(id, DecorId::Building(_)) {
        slot.insert(DecorFrostSlot(id));
    } else {
        slot.insert(DecorBaseSlot(id));
    }
    let slot = slot.id();
    let scene = w
        .spawn((
            ChildOf(slot),
            Name::new(path),
            Transform::IDENTITY,
            DecorScene {
                id,
                lod,
                frost: matches!(id, DecorId::Building(_)),
            },
        ))
        .id();
    let tr = Transform::from_matrix(mat);
    for primitive in node.mesh().unwrap().primitives() {
        let r = primitive.reader(|_| glb.blob.as_deref());
        let positions = r.read_positions().unwrap().collect::<Vec<_>>();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        if let Some(i) = r.read_indices() {
            mesh.insert_indices(Indices::U32(i.into_u32().collect()));
        }
        let handle = w.resource_mut::<Assets<Mesh>>().add(mesh);
        let e = w
            .spawn((
                ChildOf(scene),
                Mesh3d(handle),
                tr,
                global.mul_transform(tr),
                InheritedVisibility::VISIBLE,
                SceneContactTag::SolidBlocker,
            ))
            .id();
        if matches!(id, DecorId::Building(_)) {
            let tag = frost_contact_tag(w, e, SnowCoverageMode::Opaque)
                .unwrap()
                .unwrap();
            w.entity_mut(e).insert(tag);
            return e;
        }
    }
    // The branch and leaf primitives above stay real solid blockers.
    let mut caps = GlobalVegetationCaps::default();
    let built = caps.sync(w, frame, marks, frame.origin_body(), 0., &Handle::default());
    assert_eq!(built.built, 1, "{built:?}");
    caps.entity(id).unwrap()
}

impl Fixture {
    fn new(id: DecorId) -> Self {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let frame =
            LocalFrame::from_radial(terrain.ground_position(DVec3::Y).unwrap(), DVec3::Y).unwrap();
        Self::at(id, terrain, frame)
    }
    fn at(id: DecorId, terrain: ForestTerrain, frame: LocalFrame) -> Self {
        let mut w = World::new();
        w.insert_resource(Assets::<Mesh>::default());
        if id == TREE {
            // Make the real cap live beyond two entire ECS index windows.
            // These ignored rows never participate in a contact query.
            let rows = w
                .spawn_batch((0..2 * INDEX_BUDGET).map(|_| SceneContactTag::Ignore))
                .count();
            assert_eq!(rows, 2 * INDEX_BUDGET);
        }
        let ground = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let marks = GlobalObjectMarks::default();
        let economy =
            ForestEconomy::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"), false)
                .unwrap();
        let mesh = original(&mut w, frame, id, &marks, DecorLod::Lod0);

        // Start above a real upper face. Tests don't claim this fixed camera
        // is reachable on foot. Only the authoritative resolver decides hits.
        let asset = w
            .resource::<Assets<Mesh>>()
            .get(&w.get::<Mesh3d>(mesh).unwrap().0)
            .unwrap();
        let global = w.get::<GlobalTransform>(mesh).unwrap();
        let VertexAttributeValues::Float32x3(p) =
            asset.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        let idx = asset.indices().unwrap().iter().collect::<Vec<_>>();
        let top = idx
            .chunks_exact(3)
            .filter_map(|v| {
                let [a, b, c] =
                    [v[0], v[1], v[2]].map(|i| global.transform_point(Vec3::from_array(p[i])));
                let n = (b - a).cross(c - a).try_normalize()?;
                (n.y.abs() > 0.3).then_some((a + b + c) / 3.)
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        let eye = top.as_dvec3() + DVec3::Y * (0.5 * f64::from(economy.selected().reach_m));
        let aim = BodyHeatAim {
            frame,
            origin: frame.local_to_body(eye),
            forward: frame.local_to_body(-DVec3::Y) - frame.origin_body(),
            eye_height_m: eye.y,
        };
        let scene = SystemState::<SceneContactQuery>::new(&mut w);
        Self {
            w,
            scene,
            terrain,
            ground,
            marks,
            economy,
            mesh,
            aim,
        }
    }
    fn rebase_hut(&mut self, frame: LocalFrame) {
        let g = active_geometry(&self.w, self.mesh).unwrap();
        let pose = *self.w.get::<DecorBodyPose>(g.root).unwrap();
        let root = GlobalTransform::from(pose.transform(frame));
        let local = *self.w.get::<Transform>(self.mesh).unwrap();
        self.w.entity_mut(g.root).insert(root);
        self.w
            .entity_mut(self.mesh)
            .insert(root.mul_transform(local));
    }

    fn step_in_range(
        &mut self,
        finder: &mut ObjectScan,
        aim: BodyHeatAim,
        radius_m: f64,
    ) -> Result<(), String> {
        let q = self.scene.get(&self.w).unwrap();
        finder.step_in_range(
            &self.w,
            &q,
            &self.terrain,
            &self.ground,
            &self.marks,
            self.economy.selected(),
            aim,
            0.15,
            radius_m,
        )
    }

    fn step(&mut self, finder: &mut ObjectScan, aim: BodyHeatAim) {
        let q = self.scene.get(&self.w).unwrap();
        finder
            .step(
                &self.w,
                &q,
                &self.terrain,
                &self.ground,
                &self.marks,
                self.economy.selected(),
                aim,
                0.15,
            )
            .unwrap();
        let work = finder.last_work();
        assert!(
            work.rays <= 1
                && work.mask_probes <= MASK_BUDGET
                && work.index_steps <= INDEX_BUDGET
                && work.meshes <= SOURCE_BUDGET
                && work.triangles <= TRIANGLE_BUDGET,
            "{work:?}"
        );
    }
}

#[test]
fn discovery_off_axis_on_real_weaver_roof_and_generated_birch_cap() {
    for id in [HUT, TREE] {
        let mut f = Fixture::new(id);
        let initial = f.ground.snapshot();
        let wallet = f.economy.balance();
        let mut finder = ObjectScan::default();
        let away = BodyHeatAim {
            forward: DVec3::Y,
            ..f.aim
        };
        f.step(&mut finder, away);
        assert!(finder.patches().next().is_none(), "aim must miss");
        let mut work = (0, 0, 0);
        for _ in 0..128 {
            f.step(&mut finder, away);
            work.0 += finder.last_work().triangles;
            work.1 += finder.last_work().rays;
            work.2 += finder.last_work().index_steps;
            if finder.patches().next().is_some() {
                break;
            }
        }
        let p = *finder
            .patches()
            .next()
            .expect("off-axis E245 surface not found");
        if id == TREE {
            assert!(work.2 > 2 * INDEX_BUDGET);
        }
        println!(
            "OBJECT_SCAN id={id:?} index_steps={} proposed_triangles={} canonical_queries={} distance_m={:.4}",
            work.2, work.0, work.1, p.distance_m
        );
        assert_eq!(p.site.id, id);
        assert!(
            p.verified_now
                && p.coverage == 1.
                && p.distance_m <= f64::from(f.economy.selected().reach_m)
        );
        assert_eq!(f.marks.revision(), 0);
        assert_eq!(f.ground.snapshot(), initial);
        assert_eq!(f.economy.balance(), wallet);
        assert_eq!(f.economy.area(), 0.);
    }
}

#[test]
fn current_rebases_keep_discovery_alive_and_signature_tracks_elevation() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let initial = finder.signature();
    let mut triangles = 0;
    let mut aim = f.aim;
    for i in 1..8 {
        let shift = DVec3::X * (0.002 * f64::from(i));
        let support = f.aim.frame.origin_body() + shift;
        aim.frame = LocalFrame::from_radial(support, support).unwrap();
        aim.origin = f.aim.origin + shift;
        f.rebase_hut(aim.frame);
        f.step(&mut finder, aim);
        triangles += finder.last_work().triangles;
        let p = finder.patches().next().unwrap();
        assert_eq!(p.site.id, HUT);
        assert_eq!(p.distance_m, p.live_body_point.distance(aim.origin));
        assert!(finder.revisit.is_empty());
    }
    assert!(triangles > 0, "rebases must not consume every ray");
    let before = finder.signature();
    assert_ne!(before, initial);
    // Same foot pose, eye height changed. On the next aim slot a sky ray
    // must not certify this retained historical contact as visible now.
    aim.origin += DVec3::Y * 0.02;
    aim.forward = DVec3::Y;
    f.step(&mut finder, aim);
    let after = finder.signature();
    let p = after[0].unwrap();
    assert_eq!(before[0].unwrap().site, p.site);
    assert_ne!(before[0].unwrap().distance_m, p.distance_m);
    assert_eq!(p.distance_m, p.live_body_point.distance(aim.origin));
    assert!(!p.verified_now);
}

#[test]
fn map_and_eye_radius_gate_new_and_retained_contacts_before_ranking() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let hit = finder.signature()[0].unwrap();
    let tiny = hit.distance_m * 0.1;
    f.step_in_range(&mut finder, f.aim, tiny).unwrap();
    assert_eq!(finder.signature(), [None; PATCH_LIMIT]);
    finder.clear();
    // A direct E245 hit outside the camera window must never enter a slot.
    f.step_in_range(&mut finder, f.aim, tiny).unwrap();
    assert_eq!(finder.last_work().rays, 1);
    assert_eq!(finder.signature(), [None; PATCH_LIMIT]);

    // Separate the map center from the elevated test camera to isolate
    // the second (arc) predicate, keeping the very same body-space scene.
    let window = hit.distance_m * 1.5;
    let support = hit.live_body_point + DVec3::X * (window * 3.);
    let frame = LocalFrame::from_radial(support, support).unwrap();
    f.rebase_hut(frame);
    let aim = BodyHeatAim { frame, ..f.aim };
    finder.clear();
    f.step(&mut finder, aim);
    let in_reach = finder.signature()[0].unwrap();
    assert!(in_reach.distance_m < window);
    assert!(
        super::super::survey::arc_m(
            support.normalize(),
            in_reach.live_body_point.normalize(),
            f.terrain.radius_m()
        ) > window
    );
    f.step_in_range(&mut finder, aim, window).unwrap();
    assert_eq!(finder.signature(), [None; PATCH_LIMIT]);
    finder.clear();
    f.step_in_range(&mut finder, aim, window).unwrap();
    assert_eq!(finder.signature(), [None; PATCH_LIMIT]);
    finder.clear();
    f.step(&mut finder, aim);
    assert!(f.step_in_range(&mut finder, aim, f64::NAN).is_err());
    assert_eq!(finder.signature(), [None; PATCH_LIMIT]);
}

#[test]
fn real_lod_swap_reacquires_by_decor_id_only_through_a_fresh_first_hit() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let old = finder.found[0].geometry;
    assert_eq!(old.lod, DecorLod::Lod0);
    f.w.despawn(old.root);
    f.mesh = original(&mut f.w, f.aim.frame, HUT, &f.marks, DecorLod::Lod1);
    for _ in 0..128 {
        f.step(&mut finder, f.aim);
        if !finder.found.is_empty() {
            break;
        }
    }
    let current = &finder.found[0];
    assert!(current.patch.verified_now);
    assert_eq!(current.patch.site.id, old.id);
    assert_eq!(current.geometry.lod, DecorLod::Lod1);
    assert_eq!(current.geometry.mesh, f.mesh);
    assert_ne!(current.geometry.mesh, old.mesh);
    assert_eq!(finder.last_work().rays, 1);
    assert!(finder.revisit.is_empty());
    assert_eq!(f.marks.revision(), 0);
}

#[test]
fn the_visible_roof_rebinds_in_the_same_step_at_every_phase_of_the_probe_cycle() {
    // Look away after the initial contact. A periodic camera ray cannot
    // rediscover the roof and background mesh discovery must not win a race
    // against a visible target's LOD change.
    let mut missing = vec![];
    let mut changed = vec![];
    let mut max_angle_deg = 0.0_f64;
    for phase in 0..8 {
        let mut f = Fixture::new(HUT);
        let mut finder = ObjectScan::default();
        f.step(&mut finder, f.aim);
        let old = finder.found[0].geometry;
        let old_point = finder.found[0].patch.live_body_point;
        f.w.despawn(old.root);
        f.mesh = original(&mut f.w, f.aim.frame, HUT, &f.marks, DecorLod::Lod1);
        finder.keep_visible(old.id);
        finder.step = phase;
        let miss = BodyHeatAim {
            forward: DVec3::Y,
            ..f.aim
        };
        let scene = f.scene.get(&f.w).unwrap();
        finder
            .advance(
                &f.w,
                &scene,
                &f.terrain,
                &f.ground,
                &f.marks,
                f.economy.selected(),
                miss,
                0.15,
                6.,
                false,
            )
            .unwrap();
        if let Some(next) = finder.found.first() {
            assert_eq!(next.geometry.id, old.id);
            assert_eq!(next.geometry.mesh, f.mesh);
            assert_ne!(next.geometry.mesh, old.mesh);
            assert_eq!(next.geometry.lod, DecorLod::Lod1);
            assert!(next.patch.verified_now);
            assert_eq!(finder.last_work().rays, 1);
            // Any depth change belongs to the new live geometry. The
            // bearing is the same screen direction in the same frame.
            let old_ray = (old_point - miss.origin).normalize();
            let new_ray = (next.patch.live_body_point - miss.origin).normalize();
            let cos = old_ray.dot(new_ray).clamp(-1., 1.);
            max_angle_deg = max_angle_deg.max(cos.acos().to_degrees());
            if cos < 0.999999 {
                changed.push(phase);
            }
        } else {
            missing.push(phase);
        }
    }
    println!(
        "live LOD0 -> LOD1, eight phases looking away, missing={missing:?} changed={changed:?} max_angle_deg={max_angle_deg:.8}"
    );
    assert!(
        missing.is_empty(),
        "visible marker missing in phases {missing:?}"
    );
    assert!(changed.is_empty(), "bearing changed in phases {changed:?}");
}

#[test]
fn the_active_bearing_cannot_survive_a_solid_tie_on_the_replacement_mesh() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let old = finder.found[0].geometry;
    assert_eq!(old.id, HUT);
    f.w.despawn(old.root);
    f.mesh = original(&mut f.w, f.aim.frame, HUT, &f.marks, DecorLod::Lod1);
    let mesh = f.w.get::<Mesh3d>(f.mesh).unwrap().clone();
    let tr = *f.w.get::<GlobalTransform>(f.mesh).unwrap();
    let blocker =
        f.w.spawn((
            mesh,
            tr,
            InheritedVisibility::VISIBLE,
            SceneContactTag::SolidBlocker,
        ))
        .id();
    finder.keep_visible(old.id);
    // A concurrent explicit request is deferred for just the urgent rebind.
    finder.request_aim();
    f.step(&mut finder, f.aim);
    assert_eq!(finder.last_work().rays, 1);
    assert!(finder.patches().next().is_none());
    assert!(finder.requested);
    f.w.despawn(blocker);
    f.step(&mut finder, f.aim);
    assert!(!finder.requested);
    assert_eq!(finder.last_work().rays, 1);
    let replacement = finder.found.first().unwrap();
    assert_eq!(replacement.geometry.id, HUT);
    assert_eq!(replacement.geometry.mesh, f.mesh);
    assert!(replacement.patch.verified_now);
    assert_eq!(f.marks.revision(), 0);
    assert_eq!(f.economy.area(), 0.);
}

#[test]
fn continuous_remnant_survives_scalar_rounding_then_real_repeat_pays_nothing() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let cold = *finder.patches().next().unwrap();
    // Load a real E281 snapshot whose smooth shoulder passes just outside
    // the fully clear core at this actual first-hit site.
    f.marks = GlobalObjectMarks::from_snapshot(
        ObjectMarkSnapshot {
            revision: 1,
            entries: vec![ObjectMarkEntry {
                id: HUT,
                point_m: cold.site.object_point_m + Vec3::X * 0.0651,
                radius_m: 0.1,
            }],
        },
        |id| id == HUT,
    )
    .unwrap();
    assert_eq!(f.marks.scalar_at(&cold.site), Some(0));
    finder.clear();
    f.step(&mut finder, f.aim);
    let tiny = *finder.patches().next().unwrap();
    assert!(tiny.coverage > 0. && tiny.coverage < 0.5 / 255.);
    println!("OBJECT_SCAN roof continuous={} scalar=0", tiny.coverage);
    let initial = f.ground.snapshot();
    let wallet = f.economy.balance();
    for changed in [true, false] {
        let pulse = f.economy.tick_heat(1., true, true).pop().unwrap();
        let q = f.scene.get(&f.w).unwrap();
        let outcome = dispatch_consumed_pulse(
            &f.w,
            &q,
            &f.terrain,
            &mut f.ground,
            &mut f.economy,
            &mut f.marks,
            f.aim,
            0.15,
            pulse,
        )
        .unwrap();
        assert_eq!(outcome.visual_changed(), changed);
        assert_eq!(outcome.newly_thawed_m2(), 0.);
        f.step(&mut finder, f.aim);
        assert!(!finder.patches().any(|p| p.site == tiny.site));
        assert_eq!(f.marks.coverage_at(&tiny.site), Some(0.));
        assert_eq!(f.ground.snapshot(), initial);
        assert_eq!(f.economy.balance(), wallet);
        assert_eq!(f.economy.area(), 0.);
    }
}

#[test]
fn real_solid_tie_lod_replacement_and_missing_authority_fail_closed() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    f.step(&mut finder, f.aim);
    let p = *finder.patches().next().unwrap();
    let mesh = f.w.get::<Mesh3d>(f.mesh).unwrap().clone();
    let tr = *f.w.get::<GlobalTransform>(f.mesh).unwrap();
    // Actual opaque coincident primitive wins the canonical contact tie.
    let blocker =
        f.w.spawn((
            mesh,
            tr,
            InheritedVisibility::VISIBLE,
            SceneContactTag::SolidBlocker,
        ))
        .id();
    for _ in 0..8 {
        f.step(&mut finder, f.aim);
    }
    assert!(finder.patches().next().is_none());
    f.w.despawn(blocker);
    finder.clear();
    f.step(&mut finder, f.aim);
    assert_eq!(finder.patches().next().unwrap().site, p.site);
    let root = active_geometry(&f.w, f.mesh).unwrap().root;
    f.w.entity_mut(f.mesh).insert(SceneContactTag::Ignore);
    f.w.entity_mut(root).insert(DecorCurrentLod(DecorLod::Lod1));
    f.step(&mut finder, f.aim);
    assert!(finder.patches().next().is_none());
    f.w.entity_mut(root).insert(DecorCurrentLod(DecorLod::Lod0));
    let tag = frost_contact_tag(&f.w, f.mesh, SnowCoverageMode::Opaque)
        .unwrap()
        .unwrap();
    f.w.entity_mut(f.mesh).insert(tag);
    finder.clear();
    f.step(&mut finder, f.aim);
    assert_eq!(finder.patches().next().unwrap().site, p.site);

    struct Absent;
    impl ConfirmedObjectFrostRead for Absent {
        fn revision(&self) -> u64 {
            0
        }
        fn scalar_at(&self, _: &ObjectFrostSite) -> Option<u8> {
            None
        }
    }
    let q = f.scene.get(&f.w).unwrap();
    assert!(
        finder
            .step(
                &f.w,
                &q,
                &f.terrain,
                &f.ground,
                &Absent,
                f.economy.selected(),
                f.aim,
                0.15
            )
            .is_err()
    );
    assert!(finder.patches().next().is_none());
}

// The session bridge's replica module is private. Exercise the same source
// here in isolation, just as forest_global_object_replica_cpu does. No extra
// production state, sockets, save slot or synthetic guest frost implementation.
// The newer E249 object adapter also looks up its sibling paging codec
// through super. Mirror the available transport exports in this test only.
// On Compact-only sources the codec and the import's users are both absent.
#[allow(unused_imports)]
use crate::transport::*;
#[path = "../global_object_replica.rs"]
mod replica_under_test;

#[test]
fn guest_only_sees_committed_object_delta_and_rejoin_never_reuses_old_hit() {
    use crate::{
        layout::{ForestLayout, ForestLayoutSettings},
        preview_world_placements::place_village,
        preview_world_support::SupportedBuilding,
        replica::WorldIdentity,
        transport::SessionBinding,
    };
    use replica_under_test::{GuestObjectReplica, ObjectReplicaDelta};
    use std::sync::Arc;
    let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
    let layout = Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
    let hut = layout
        .villages()
        .iter()
        .find_map(|v| {
            place_village(&layout, &terrain, v.id)
                .ok()?
                .buildings
                .into_iter()
                .find(|b| b.model.ends_with("huette_weber"))
        })
        .expect("seeded E246 hut");
    let b = SupportedBuilding::new(&terrain, &hut).unwrap().frame;
    let frame = LocalFrame::from_axes(b.origin, b.right, b.up, b.back).unwrap();
    let mut f = Fixture::at(
        DecorId::Building(hut.id),
        ForestTerrain::new(terrain.seed(), terrain.radius_m()).unwrap(),
        frame,
    );
    let bind = |session| {
        SessionBinding::new(
            WorldIdentity {
                epoch: 42,
                profile: 88,
            },
            3,
            session,
        )
        .unwrap()
    };
    let mut guest = GuestObjectReplica::new(bind(1), terrain, layout).unwrap();
    let mut scan = ObjectScan::default();
    let observe = |f: &mut Fixture, scan: &mut ObjectScan, replica: &GuestObjectReplica| {
        let q = f.scene.get(&f.w).unwrap();
        scan.step(
            &f.w,
            &q,
            &f.terrain,
            &f.ground,
            replica,
            f.economy.selected(),
            f.aim,
            0.15,
        )
    };
    assert!(observe(&mut f, &mut scan, &guest).is_err());
    let before = f.marks.snapshot();
    guest.install_snapshot(bind(1), 0, before.clone()).unwrap();
    observe(&mut f, &mut scan, &guest).unwrap();
    let cold = *scan.patches().next().unwrap();
    assert_eq!(cold.site.id, DecorId::Building(hut.id));
    let pulse = f.economy.tick_heat(1., true, true).pop().unwrap();
    let q = f.scene.get(&f.w).unwrap();
    let outcome = dispatch_consumed_pulse(
        &f.w,
        &q,
        &f.terrain,
        &mut f.ground,
        &mut f.economy,
        &mut f.marks,
        f.aim,
        0.15,
        pulse,
    )
    .unwrap();
    assert!(outcome.visual_changed());
    assert_eq!(outcome.newly_thawed_m2(), 0.);
    let after = f.marks.snapshot();
    let delta = ObjectReplicaDelta::between(&before, &after)
        .unwrap()
        .unwrap();
    // A real host write alone does not change the guest view.
    observe(&mut f, &mut scan, &guest).unwrap();
    assert!(
        scan.patches()
            .any(|p| p.site == cold.site && p.coverage == 1.)
    );
    guest.apply_delta(bind(1), 1, delta.clone()).unwrap();
    observe(&mut f, &mut scan, &guest).unwrap();
    assert!(!scan.patches().any(|p| p.site == cold.site));
    guest.begin_session(bind(2)).unwrap();
    assert!(guest.read().is_none());
    assert!(observe(&mut f, &mut scan, &guest).is_err());
    assert!(scan.patches().next().is_none());
    assert!(guest.apply_delta(bind(1), 2, delta).is_err());
    guest.install_snapshot(bind(2), 0, after.clone()).unwrap();
    observe(&mut f, &mut scan, &guest).unwrap();
    assert!(scan.patches().next().is_none());
    assert_eq!(guest.snapshot(), Some(after));
}

#[test]
fn explicit_aim_has_priority_over_background_discovery_and_only_verified_hits_publish() {
    let mut f = Fixture::new(HUT);
    let mut finder = ObjectScan::default();
    let miss = BodyHeatAim {
        forward: DVec3::Y,
        ..f.aim
    };
    f.step(&mut finder, miss);
    assert_eq!(finder.patches().count(), 0);
    finder.request_aim();
    let q = f.scene.get(&f.w).unwrap();
    finder
        .advance(
            &f.w,
            &q,
            &f.terrain,
            &f.ground,
            &f.marks,
            f.economy.selected(),
            f.aim,
            0.15,
            6.,
            false,
        )
        .unwrap();
    assert_eq!(finder.last_work().rays, 1);
    let p = *finder.patches().next().unwrap();
    assert!(p.verified_now);
    assert_eq!(p.site.id, HUT);
    let saved = f.ground.snapshot();
    f.marks = GlobalObjectMarks::from_snapshot(
        ObjectMarkSnapshot {
            revision: 1,
            entries: vec![ObjectMarkEntry {
                id: HUT,
                point_m: p.site.object_point_m,
                radius_m: 0.1,
            }],
        },
        |id| id == HUT,
    )
    .unwrap();
    let q = f.scene.get(&f.w).unwrap();
    finder
        .advance(
            &f.w,
            &q,
            &f.terrain,
            &f.ground,
            &f.marks,
            f.economy.selected(),
            f.aim,
            0.15,
            6.,
            false,
        )
        .unwrap();
    assert_eq!(finder.last_work().rays, 0);
    assert_eq!(
        finder.patches().count(),
        0,
        "even a deferred ray cannot leave a cleared site"
    );
    let mut guided = 0;
    for _ in 0..24 {
        f.step(&mut finder, miss);
        guided += finder.last_work().mask_probes;
        for result in finder.patches() {
            assert_eq!(f.marks.coverage_at(&result.site), Some(result.coverage));
            assert!(result.coverage > 0.);
            assert_ne!(result.site, p.site);
        }
    }
    assert!(guided > 0);
    assert_eq!(f.ground.snapshot(), saved);
    assert_eq!(f.marks.revision(), 1);
    println!("confirmed E281 directed samples={guided} max_per_step={MASK_BUDGET}");
}

#[test]
fn label_uses_only_the_matching_resident_and_survives_reranking_without_another_walk() {
    use crate::{
        global_decor_stream::{DecorAnchor, DecorResident},
        layout::{VegetationAnchor, VegetationKind},
        locale::Language,
        restscanner::{
            page::title,
            survey::{List, Source, Target},
        },
    };
    let mut f = Fixture::new(TREE);
    let mut finder = ObjectScan::default();
    for _ in 0..128 {
        f.step(&mut finder, f.aim);
        if finder.patches().next().is_some() {
            break;
        }
    }
    let patch = *finder.patches().next().expect("loaded birch");
    let row = Target {
        source: Source::Coating(patch),
        dir: patch.live_body_point.normalize(),
        distance_m: patch.distance_m,
    };
    let label = |id, kind| DecorResident {
        lod: DecorLod::Lod0,
        anchor: DecorAnchor::Vegetation(VegetationAnchor {
            id: VegetationId(id),
            kind,
            direction: row.dir,
            ground_position: row.dir * f.terrain.radius_m(),
            yaw_radians: 0.,
            scale_hint: 1.,
        }),
    };
    let residents = [
        label(75, VegetationKind::Conifer),
        label(74, VegetationKind::Birch),
    ];
    let base = List {
        rows: vec![row],
        ..Default::default()
    };
    let mut first = base.clone();
    first.describe(&List::default(), residents.iter());
    assert_eq!(title(first.rows[0], Language::De), "Birke");
    let mut next = base;
    next.describe(
        &first,
        std::iter::from_fn(|| panic!("no repeat index traversal")),
    );
    assert_eq!(title(next.rows[0], Language::En), "Birch");
    assert_eq!(row.key(), next.rows[0].key());
}


#[test]
fn fair_object_turns_do_not_skip_unexamined_faces_or_wrap_gaps() {
    // Each fair turn consumes a single candidate; normal turns can use
    // their larger bounded slice. The next lap revisits every actual face
    // using a different interior sample, including the final short tail.
    let mut source = Source { entity: Entity::PLACEHOLDER, triangle: 0, sweep: 0 };
    for (count, expected) in [(1, vec![(0, 0)]), (3, vec![(1, 0), (2, 0), (3, 0)]),
        (1, vec![(4, 0)]), (3, vec![(0, 1), (1, 1), (2, 1)]),
        (3, vec![(3, 1), (4, 1), (0, 2)])] {
        let actual: Vec<_> = (0..count).map(|_| source.next_face(5)).collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn nearest_clipped_remnant_proposal_stays_visible_and_in_actual_reach() {
    // The highest-alpha tip and centroid are both out of range; the
    // nearest point of the *whole triangle* is on discarded bare mesh.
    // However, an actual narrow positive-alpha fragment is reachable.
    let positions = [[0., 0., 0.], [10., 0., 0.], [0., 10., 0.]];
    let alpha = [[1.,1.,1.,0.], [1.,1.,1.,0.], [1.,1.,1.,0.00011]];
    let view = Faces { positions: &positions, indices: None, alpha: Some(&alpha) };
    let p = positions.map(Vec3::from_array);
    let a = alpha.map(|c| c[3]);
    let eye = Vec3::new(0.10, 8.85, 0.10);
    let reach = 0.5;
    assert!(interpolated_alpha(p,a,closest_point(p,eye).unwrap()).unwrap() <= SNOW_DISCARD_ALPHA);
    assert!(eye.distance(p[2]) > reach);
    for sweep in 0..8 {
        let target = view.propose(0,sweep,&GlobalTransform::IDENTITY,eye,Vec3::Y,reach)
            .expect("reachable visible fragment");
        assert!(target.distance <= reach);
        assert!(interpolated_alpha(p,a,target.point).unwrap() > SNOW_DISCARD_ALPHA,
                "sweep {sweep}: {:?}",target.point);
    }
    // As with every proposal, no authority or receipt has been touched.
    // Existing real GLB/mark/solid-tie tests prove publication stays at E245.
    assert!(view.propose(0,0,&GlobalTransform::IDENTITY,eye,Vec3::Y,0.15).is_none());
}


#[test]
fn actual_in_place_geometry_publication_retires_stale_bearing_without_extra_ray() {
    let mut f = Fixture::new(HUT);
    let mut scan = ObjectScan::default();
    f.step(&mut scan,f.aim);
    let old = scan.found[0].patch;
    let mesh = f.w.get::<Mesh3d>(f.mesh).unwrap().0.clone();
    // As the real deform/cap publishers do, keep the same asset handle and
    // entity while replacing its vertices and paired local bounds. The frost
    // authority is deliberately unchanged, so rereading it alone is insufficient.
    f.w.increment_change_tick();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    {
        let mut meshes = f.w.resource_mut::<Assets<Mesh>>();
        let mut actual = meshes.get_mut(&mesh).unwrap();
        let VertexAttributeValues::Float32x3(mut moved) =
            actual.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().clone()
        else { panic!("expected authored mesh positions") };
        for p in &mut moved {
            p[0] += 100.;
            let q = Vec3::from_array(*p);
            lo = lo.min(q); hi = hi.max(q);
        }
        actual.insert_attribute(Mesh::ATTRIBUTE_POSITION,moved);
    }
    f.w.entity_mut(f.mesh).insert(Aabb::from_min_max(lo,hi));
    scan.keep_visible(old.site.id);
    let q = f.scene.get(&f.w).unwrap();
    scan.advance(&f.w,&q,&f.terrain,&f.ground,&f.marks,
        f.economy.selected(),f.aim,0.15,6.,false).unwrap();
    assert_eq!(f.marks.coverage_at(&old.site),Some(old.coverage));
    assert_eq!(scan.last_work().rays,1);
    assert!(scan.patches().next().is_none(),"old live point must not remain published");
    assert_eq!(f.economy.area(),0.);
}
