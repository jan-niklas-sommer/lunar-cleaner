use super::super::GlobalBuildingFrostDeform;
use super::*;
use crate::{
    global_decor_render::{DecorBaseSlot, DecorCurrentLod, DecorIdentity, DecorScene},
    global_decor_stream::DecorLod,
    global_object_frost::{GlobalObjectMarks, ObjectMarkSnapshot},
    layout::VegetationId,
};
use bevy::math::DVec3;

#[test]
fn original_ice_clear_requires_settled_same_scene_stamp_and_frame() {
    let mut w = World::new();
    let mut meshes = Assets::<Mesh>::default();
    let id = DecorId::Vegetation(VegetationId(74));
    let frame = LocalFrame::from_radial(DVec3::Y * 2000., DVec3::Y).unwrap();
    let shifted = LocalFrame::from_radial(DVec3::X * 2000., DVec3::X).unwrap();
    let pose = DecorBodyPose::from_frame(frame);
    let lod = DecorLod::Lod0;
    let root = w
        .spawn((DecorIdentity(id), DecorCurrentLod(lod), pose))
        .id();
    let slot = w
        .spawn((ChildOf(root), DecorBaseSlot(id), Transform::IDENTITY))
        .id();
    let base = w
        .spawn((
            ChildOf(slot),
            DecorScene {
                id,
                lod,
                frost: false,
            },
            Transform::IDENTITY,
        ))
        .id();
    let original = meshes.add(Cuboid::new(0.10, 0.10, 0.10));
    w.spawn((
        Mesh3d(original.clone()),
        ChildOf(base),
        Transform::IDENTITY,
        SceneContactTag::SolidBlocker,
    ));
    w.insert_resource(meshes);
    let settings = IceSettings::load(std::path::Path::new("assets")).unwrap();
    let palette = IcePalette {
        settings,
        near: default(),
        distant: default(),
        level: 2,
        shader: default(),
    };
    let skin = Skin::from_scene(&w, root, base, Family::Wood, settings).unwrap();
    let mesh = skin.mesh().unwrap();
    let bounds = mesh.get_aabb().unwrap();
    let mesh = w.resource_mut::<Assets<Mesh>>().add(mesh);
    let template = Arc::new(Template { skin, mesh, bounds });
    let row = ObjectMarkEntry {
        id,
        point_m: Vec3::ZERO,
        radius_m: 1.,
    };
    let marks = GlobalObjectMarks::from_snapshot(
        ObjectMarkSnapshot {
            revision: 1,
            entries: vec![row.clone()],
        },
        |check| check == id,
    )
    .unwrap();
    let stamp = marks.presentation_stamp().unwrap();
    let mut b = GlobalBuildingFrostDeform::default();
    b.mark_revision = Some(stamp);
    b.mark_cache.insert(id, vec![row.clone()]);
    b.coatings.presented = Some(frame);
    let clear =
        |b: &GlobalBuildingFrostDeform, w: &World| b.original_ice_clear(w, id, base, frame, stamp);
    assert!(!clear(&b, &w)); // absent data is never proof
    b.coatings.exempt.push((id, base));
    assert!(clear(&b, &w)); // only an explicit current exclusion qualifies
    w.entity_mut(base).insert(Visibility::Hidden);
    assert!(!clear(&b, &w));
    // Both flags must be propagated by the active scene before admission.
    // A component removal alone would leave Bevy's inherited flag hidden.
    w.entity_mut(base)
        .insert((Visibility::Inherited, InheritedVisibility::HIDDEN));
    assert!(!clear(&b, &w));
    w.entity_mut(base).insert(InheritedVisibility::VISIBLE);
    assert!(clear(&b, &w));
    b.coatings.exempt.clear();
    let mut coat = Coat {
        root,
        base,
        paired: None,
        pose,
        frame,
        template,
        draw: None,
        local: None,
        owned: None,
        applied: vec![],
        moving: false,
    };
    coat.spawn(&mut w, id, &palette).unwrap();
    let near = coat.draw.as_ref().unwrap().near;
    let far = coat.draw.as_ref().unwrap().far;
    assert!(w.get::<SceneContactTag>(near).is_some());
    assert!(w.get::<SceneContactTag>(far).is_none());
    b.coatings.active.insert(id, coat);
    let tick = |b: &mut GlobalBuildingFrostDeform, w: &mut World, f, step| {
        b.coatings
            .active
            .get_mut(&id)
            .unwrap()
            .update(
                w,
                &palette,
                f,
                &marks,
                std::slice::from_ref(&row),
                step,
                false,
            )
            .unwrap();
    };
    tick(&mut b, &mut w, frame, 0.25);
    assert!(!clear(&b, &w));
    assert_eq!(w.get::<Mesh3d>(near), w.get::<Mesh3d>(far));
    tick(&mut b, &mut w, frame, 1.);
    assert!(clear(&b, &w));
    assert!(w.get_entity(near).is_err() && w.get_entity(far).is_err());
    assert!(w.resource::<Assets<Mesh>>().contains(&original));
    assert!(!b.original_ice_clear(&w, id, base, shifted, stamp));
    let next = ObjectPresentationStamp {
        generation: 1,
        ..stamp
    };
    assert!(!b.original_ice_clear(&w, id, base, frame, next));
    tick(&mut b, &mut w, shifted, 1.);
    b.coatings.presented = Some(shifted);
    assert!(b.original_ice_clear(&w, id, base, shifted, stamp));
    w.entity_mut(root).insert(DecorCurrentLod(DecorLod::Lod1));
    assert!(!b.original_ice_clear(&w, id, base, shifted, stamp));
    w.entity_mut(root).insert(DecorCurrentLod(lod));
    b.mark_cache.remove(&id);
    assert!(!b.original_ice_clear(&w, id, base, shifted, stamp));
    b.clear(&mut w);
    assert!(!b.original_ice_clear(&w, id, base, shifted, stamp));
}
