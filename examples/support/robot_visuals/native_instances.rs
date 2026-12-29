//! E268 combined-station witness for the articulated presentation.
//! Keep the original root checks for each installed GLB. The deep walk
//! distinguishes the one physical hull from its visual LODs and the jets.
use super::*;
use bevy::camera::visibility::VisibilityRange;

pub(super) fn current(
    world: &World,
    row: &Resident,
    model: &Model,
    expected: Affine3A,
    visible: bool,
    deep: bool,
) -> bool {
    let v = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let matches = native_homebase::propagated_affine_matches;
    if world.get::<ChildOf>(row.root).is_some()
        || world.get::<Visibility>(row.root) != Some(&v)
        || world
            .get::<InheritedVisibility>(row.root)
            .is_none_or(|value| value.get() != visible)
        || world
            .get::<Transform>(row.root)
            .is_none_or(|t| !matches(t.compute_affine(), expected))
        || world
            .get::<GlobalTransform>(row.root)
            .is_none_or(|t| !matches(t.affine(), expected))
        || world
            .get::<Children>(row.root)
            .is_none_or(|c| c.len() != row.rig.roots.len())
    {
        return false;
    }
    let seated = expected * row.correction.compute_affine();
    for (root, asset) in row.rig.roots.into_iter().zip(&model.visuals.assets) {
        if world.get::<ChildOf>(root).map(ChildOf::parent) != Some(row.root)
            || world.get::<Transform>(root) != Some(&row.correction)
            || !native_industry_scene::current_original_instance(
                world, root, asset, seated, visible, false,
            )
        {
            return false;
        }
    }
    if !deep {
        return true;
    }
    if !row.rig.outlets_current(world) {
        return false;
    }

    // The building walker requires every descendant to be a solid blocker.
    // Instead, account for every bound primitive exactly once with its own
    // role. Unknown, moved, removed or newly colliding mesh children fail.
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return false;
    };
    let Some(materials) = world.get_resource::<Assets<StandardMaterial>>() else {
        return false;
    };
    let bands = robot_visuals::bands(matches!(row.position.kind, RobotKind::Large));
    let mut expected_meshes: BTreeMap<_, _> = row
        .rig
        .primitives()
        .map(|(lod, id)| (id, Some(lod)))
        .chain(row.rig.effect_meshes().map(|id| (id, None)))
        .collect();
    for (lod, root) in row.rig.roots.into_iter().enumerate() {
        let mut stack = vec![(root, expected, visible)];
        let mut count = 0;
        let mut found = false;
        while let Some((id, parent, parent_visible)) = stack.pop() {
            count += 1;
            if count > 8192 || stack.len() > 8192 {
                return false;
            }
            let pose = world
                .get::<Transform>(id)
                .map_or(parent, |t| parent * t.compute_affine());
            let shown = parent_visible && world.get::<Visibility>(id) != Some(&Visibility::Hidden);
            if !pose.is_finite() {
                return false;
            }
            if let Some(mesh) = world.get::<Mesh3d>(id) {
                let Some(role) = expected_meshes.remove(&id) else {
                    return false;
                };
                let tag = if role == Some(0) {
                    SceneContactTag::SolidBlocker
                } else {
                    SceneContactTag::Ignore
                };
                if role.unwrap_or(0) != lod
                    || world.get::<SceneContactTag>(id) != Some(&tag)
                    || world.get::<VisibilityRange>(id) != role.map(|i| &bands[i])
                    || (role.is_some() && shown != visible)
                    || !meshes.contains(mesh.0.id())
                    || world
                        .get::<MeshMaterial3d<StandardMaterial>>(id)
                        .is_none_or(|m| !materials.contains(m.0.id()))
                    || world
                        .get::<InheritedVisibility>(id)
                        .is_none_or(|v| v.get() != shown)
                    || world
                        .get::<GlobalTransform>(id)
                        .is_none_or(|g| !matches(g.affine(), pose))
                {
                    return false;
                }
                found |= role.is_some();
            }
            if let Some(children) = world.get::<Children>(id) {
                stack.extend(children.iter().map(|e| (e, pose, shown)));
            }
        }
        if !found {
            return false;
        }
    }
    expected_meshes.is_empty()
}
