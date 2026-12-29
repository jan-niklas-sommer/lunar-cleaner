//! Exercise the real Bevy picker and the shared mark owner, including the
//! original solid behind the coating. No terrain, payment or extra ray solver.
use super::*;
use bevy::{asset::RenderAssetUsages, ecs::system::SystemState, mesh::PrimitiveTopology};

const HUT: DecorId = DecorId::Building(PlacementId {
    seed: 42,
    village: VillageId(5),
    slot: 1,
});
const TREE: DecorId = DecorId::Vegetation(VegetationId(74));
const REST: f32 = -0.0625;

fn vertices(z: f32) -> Vec<[f32; 3]> {
    vec![[0., 0., z], [0., 1., z], [1., 0., z]]
}

fn face(z: f32, alpha: f32) -> Mesh {
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD,
    );
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices(z));
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1., 1., 1., alpha]; 3]);
    m.insert_indices(Indices::U32(vec![0, 1, 2]));
    m
}

fn scene(id: DecorId) -> (World, LocalFrame, Entity) {
    let mut w = World::new();
    let frame = LocalFrame::from_radial(DVec3::Y * 2000., DVec3::Y).unwrap();
    let mut pose = DecorBodyPose::from_frame(frame);
    pose.scale = Vec3::splat(2.);
    let tr = GlobalTransform::from(pose.transform(frame));
    let lod = DecorLod::Lod0;
    let root = w
        .spawn((DecorIdentity(id), DecorCurrentLod(lod), pose, tr))
        .id();
    let mut mount = |frost: bool| {
        let slot = if frost {
            w.spawn((ChildOf(root), DecorFrostSlot(id))).id()
        } else {
            w.spawn((ChildOf(root), DecorBaseSlot(id))).id()
        };
        w.spawn((ChildOf(slot), DecorScene { id, lod, frost })).id()
    };
    let base = mount(false);
    let paired_frost = matches!(id, DecorId::Building(_)).then(|| mount(true));
    let mut meshes = Assets::<Mesh>::default();
    w.spawn((
        ChildOf(base),
        Mesh3d(meshes.add(face(0., 1.))),
        tr,
        InheritedVisibility::VISIBLE,
        SceneContactTag::SolidBlocker,
    ));
    let ice = w
        .spawn((
            Mesh3d(meshes.add(face(REST, 1.))),
            tr,
            InheritedVisibility::VISIBLE,
            IceFrostAttachment {
                id,
                base,
                paired_frost,
                produced_frame: frame,
            },
        ))
        .id();
    w.insert_resource(meshes);
    let tag = frost_contact_tag(&w, ice, SnowCoverageMode::ShaderVertexAlpha)
        .unwrap()
        .unwrap();
    w.entity_mut(ice).insert(tag);
    (w, frame, ice)
}

fn pulse(
    w: &mut World,
    f: LocalFrame,
    marks: &mut GlobalObjectMarks,
) -> Result<ObjectMarkResult, ObjectFrostError> {
    let ray = AimRay::new(Vec3::new(0.25, 0.5, -0.5), Vec3::Z, 1.).unwrap();
    let mut state = SystemState::<SceneContactQuery>::new(w);
    let q = state.get(w).unwrap();
    marks.confirm_reachable(w, &q, f, ray, GroundWitness::Miss, 0.35, 0.04)
}

#[test]
fn actual_receding_face_grows_one_mark_at_the_same_scaled_rest_point() {
    for id in [HUT, TREE] {
        let (mut w, frame, ice) = scene(id);
        let mut marks = GlobalObjectMarks::default();
        let ObjectContactOutcome::Object(first) = pulse(&mut w, frame, &mut marks).unwrap().outcome
        else {
            panic!("no initial hit")
        };
        assert_eq!(first.geometry.mesh, ice);
        assert_eq!(first.site.id, id);
        assert_eq!(first.site.object_point_m, Vec3::new(0.25, 0.5, 2. * REST));
        let before = marks.snapshot();
        let original = w.get::<Mesh3d>(ice).unwrap().0.clone();
        let live = REST * 0.25;
        let owned = w.resource_mut::<Assets<Mesh>>().add(face(live, 1.));
        let rest = vertices(REST)
            .into_iter()
            .map(|p| Vec3::from_array(p).as_dvec3())
            .collect();
        let map = DeformedObjectRestMap::new(
            first.geometry,
            original.id(),
            owned.id(),
            rest,
            vertices(live),
            vec![0, 1, 2],
        )
        .unwrap();
        w.entity_mut(ice)
            .insert((Mesh3d(owned), DeformedObjectMesh, map));
        let ObjectContactOutcome::Object(next) = pulse(&mut w, frame, &mut marks).unwrap().outcome
        else {
            panic!("lost moving face")
        };
        // The live hit has moved farther than the mark merge threshold.
        assert!(next.live_body_point.distance(first.live_body_point) > 0.09);
        assert_eq!(next.site, first.site);
        let after = marks.snapshot();
        assert_eq!(after.entries.len(), 1);
        assert_eq!(after.entries[0].point_m, first.site.object_point_m);
        assert!(after.entries[0].radius_m > before.entries[0].radius_m);
        w.entity_mut(ice).remove::<DeformedObjectRestMap>();
        assert_eq!(
            pulse(&mut w, frame, &mut marks).unwrap_err(),
            ObjectFrostError::AuthorityChanged
        );
        assert_eq!(marks.snapshot(), after);
    }
}

#[test]
fn stale_frame_lod_or_wrong_cabin_pair_cannot_authorize_heat() {
    let (mut w, frame, ice) = scene(HUT);
    let geometry = active_geometry(&w, ice).unwrap();
    let binding = *w.get::<IceFrostAttachment>(ice).unwrap();
    let mut marks = GlobalObjectMarks::default();
    w.get_mut::<IceFrostAttachment>(ice).unwrap().produced_frame =
        frame.with_origin(frame.origin_body() + DVec3::X).unwrap();
    assert_eq!(
        pulse(&mut w, frame, &mut marks).unwrap_err(),
        ObjectFrostError::InvalidPose
    );
    w.entity_mut(ice).insert(IceFrostAttachment {
        id: TREE,
        ..binding
    });
    assert_eq!(
        pulse(&mut w, frame, &mut marks).unwrap_err(),
        ObjectFrostError::ForeignOrMalformedHierarchy
    );
    w.entity_mut(ice).insert(binding);
    w.get_mut::<DecorScene>(binding.base).unwrap().lod = DecorLod::Lod1;
    assert_eq!(
        pulse(&mut w, frame, &mut marks).unwrap_err(),
        ObjectFrostError::StaleOrHidden
    );
    w.get_mut::<DecorScene>(binding.base).unwrap().lod = geometry.lod;
    w.get_mut::<DecorCurrentLod>(geometry.root).unwrap().0 = DecorLod::Lod2;
    assert_eq!(
        pulse(&mut w, frame, &mut marks).unwrap_err(),
        ObjectFrostError::StaleOrHidden
    );
    w.get_mut::<DecorCurrentLod>(geometry.root).unwrap().0 = geometry.lod;
    w.entity_mut(geometry.scene).insert(Visibility::Hidden);
    assert_eq!(
        pulse(&mut w, frame, &mut marks).unwrap_err(),
        ObjectFrostError::StaleOrHidden
    );
    assert_eq!(marks.revision(), 0);
}

#[test]
fn discarded_or_removed_ice_leaves_the_original_solid_in_front() {
    for id in [HUT, TREE] {
        let (mut w, frame, ice) = scene(id);
        let mut marks = GlobalObjectMarks::default();
        let mesh = w.get::<Mesh3d>(ice).unwrap().0.clone();
        let closer = w.resource_mut::<Assets<Mesh>>().add(face(-0.25, 1.));
        let wall = w
            .spawn((
                Mesh3d(closer),
                GlobalTransform::IDENTITY,
                InheritedVisibility::VISIBLE,
                SceneContactTag::SolidBlocker,
            ))
            .id();
        assert_eq!(
            pulse(&mut w, frame, &mut marks).unwrap().outcome,
            ObjectContactOutcome::SolidBlocked { distance_m: 0.25 }
        );
        w.despawn(wall);
        *w.resource_mut::<Assets<Mesh>>().get_mut(&mesh).unwrap() = face(REST, 0.);
        for removed in [false, true] {
            if removed {
                w.despawn(ice);
            }
            let result = pulse(&mut w, frame, &mut marks).unwrap();
            assert_eq!(
                result.outcome,
                ObjectContactOutcome::SolidBlocked { distance_m: 0.5 }
            );
            assert!(!result.changed);
        }
        assert_eq!(marks.revision(), 0);
    }
}
