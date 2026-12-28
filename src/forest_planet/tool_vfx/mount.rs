//! Camera-relative E226 originals. All instances bind once, only the selected rig is visible.
//! The mount and both gloves use one common perspective-preserving transform.
use super::{Frame, IDS};
use bevy::{
    asset::UntypedAssetLoadFailedEvent,
    gltf::GltfAssetLabel,
    light::NotShadowCaster,
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

#[derive(Resource, Default)]
pub(crate) struct Outlets(pub [Option<Vec3>; 2]);

#[derive(Resource)]
pub(super) struct Pool {
    tools: Vec<(&'static str, Entity)>,
    hands: [Entity; 2],
}

#[derive(Component, Default)]
pub(super) struct Rig {
    grips: [Option<Vec3>; 2],
    tips: [Option<Vec3>; 2],
    fingers: Vec<(Entity, f32)>,
    strike: Option<Entity>,
    dial: Option<Entity>,
}

pub(super) fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let root = commands
        .spawn((
            Name::new("E226 Ego"),
            Transform::default(),
            Visibility::Inherited,
        ))
        .id();
    let mut slot = |name: &'static str, path: String| {
        commands
            .spawn((
                Name::new(name),
                ChildOf(root),
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
                Visibility::Hidden,
            ))
            .observe(bind)
            .id()
    };
    let tools = IDS[1..]
        .iter()
        .map(|&id| (id, slot(id, format!("models/e226/{id}_lod0.glb"))))
        .collect();
    // E240 latest authored cozy gloves. Keep the existing rig/skin binding;
    // do not silently substitute the historical models/player assets.
    let hands = ["hand_r", "hand_l"].map(|id| {
        slot(
            id,
            format!("forest/claude/infrastructure/equipment/{id}_lod0.glb"),
        )
    });
    commands.insert_resource(Pool { tools, hands });
    commands.init_resource::<Outlets>();
}
// Resolve only this instance, once. E226 markers are static relative to the
// mount. Compose the import hierarchy locally so the first frame does not
// depend on TransformSystems::Propagate from the previous camera position.
fn bind(
    ready: On<WorldInstanceReady>,
    names: Query<&Name>,
    children: Query<&Children>,
    nodes: Query<(&Transform, &ChildOf, Option<&Name>, Has<Mesh3d>)>,
    mut commands: Commands,
) {
    let Ok(name) = names.get(ready.entity) else {
        return;
    };
    let id = name.as_str();
    // Invalidate stale entity references on a malformed hot reload.
    commands.entity(ready.entity).remove::<Rig>();
    let mut rig = Rig::default();
    let mut drawable = false;
    for entity in children.iter_descendants(ready.entity) {
        let Ok((tr, parent, name, mesh)) = nodes.get(entity) else {
            continue;
        };
        if mesh {
            drawable = true;
            commands.entity(entity).insert(NotShadowCaster);
        }
        let Some(name) = name else { continue };
        let slot = match name.as_str() {
            "Grip_R" => &mut rig.grips[0],
            "Grip_L" => &mut rig.grips[1],
            "Effect" => &mut rig.tips[0],
            "Effect_L" => &mut rig.tips[1],
            "Joint_Strike" => {
                rig.strike = Some(entity);
                continue;
            }
            "Joint_Dial" => {
                rig.dial = Some(entity);
                continue;
            }
            key if key.starts_with("Joint_Finger_") => {
                rig.fingers
                    .push((entity, if key.ends_with("_Tip") { 0.76 } else { 1. }));
                continue;
            }
            _ => continue,
        };
        let mut point = tr.translation;
        let mut ancestor = parent.parent();
        while ancestor != ready.entity {
            let Ok((local, edge, ..)) = nodes.get(ancestor) else {
                error!("E226: missing parent for {name}");
                return;
            };
            point = local.transform_point(point);
            ancestor = edge.parent();
        }
        *slot = Some(point);
    }
    let missing = match id {
        "hand_r" if rig.grips[0].is_none() => Some("Grip_R"),
        "hand_l" if rig.grips[1].is_none() => Some("Grip_L"),
        "hand_l" | "hand_r" => (rig.fingers.len() != 8).then_some("Joint_Finger_*"),
        _ if rig.grips[0].is_none() => Some("Grip_R"),
        _ if rig.tips[0].is_none() => Some("Effect"),
        "doppel_unkrautbrenner" if rig.tips[1].is_none() => Some("Effect_L"),
        "feuerstock" if rig.strike.is_none() => Some("Joint_Strike"),
        "feuerzeug" if rig.dial.is_none() => Some("Joint_Dial"),
        "feuerstock"
        | "doppel_unkrautbrenner"
        | "flammenwerfer"
        | "grosser_flammenwerfer"
        | "lava_gun"
        | "lavawerfer"
        | "plasmagewehr"
        | "plasmawerfer"
            if rig.grips[1].is_none() =>
        {
            Some("Grip_L")
        }
        _ => None,
    };
    if let Some(marker) = missing.or((!drawable).then_some("Mesh3d")) {
        error!("E226: {id} missing {marker}, hiding rig");
        return;
    }
    commands.entity(ready.entity).insert(rig);
}

// Composition in the default 45° vertical field of view. Move the entire rig
// toward the eye for close hits, including both gloves and effect anchors.
// Uniform scaling about the eye preserves the projected silhouette.
fn placement(frame: &Frame, tips: [Option<Vec3>; 2]) -> Transform {
    let offset = match frame.id {
        "feuerstock" => Vec3::new(0.125, -0.192, -0.54),
        "feuerzeug" | "sturmfeuerzeug" => Vec3::new(0.163, -0.186, -0.52),
        "bunsenbrenner" | "unkrautbrenner" | "doppel_unkrautbrenner" => {
            Vec3::new(0.197, -0.220, -0.61)
        }
        _ => Vec3::new(0.267, -0.285, -0.685),
    };
    let depth = tips
        .into_iter()
        .flatten()
        .map(|tip| -(tip + offset).z)
        .fold(0., f32::max);
    let mut scale = frame
        .end
        .map_or(1., |end| {
            let distance = (end - frame.eye.translation).dot(*frame.eye.forward());
            (0.66 * distance / depth).clamp(0., 1.)
        })
        .min((frame.clearance * 0.68 / depth).clamp(0., 1.));
    // The outlet can be nearer a slanted wall than the centre of the view.
    // Pull both gloves back together with the most constrained tip.
    if let Some((point, n)) = frame.surface {
        let room = (frame.eye.translation - point).dot(n).max(0.);
        for tip in tips.into_iter().flatten() {
            let reach = -(frame.eye.rotation * (tip + offset)).dot(n);
            if reach > 0. {
                scale = scale.min((0.72 * room / reach).clamp(0., 1.));
            }
        }
    }
    Transform::from_translation(frame.eye.transform_point(offset * scale))
        .with_rotation(frame.eye.rotation)
        .with_scale(Vec3::splat(scale))
}

pub(super) fn pose(
    mut failures: MessageReader<UntypedAssetLoadFailedEvent>,
    assets: Res<AssetServer>,
    frame: Res<Frame>,
    pool: Res<Pool>,
    mut outlets: ResMut<Outlets>,
    rigs: Query<(&Rig, &WorldAssetRoot)>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
) {
    for failure in failures.read() {
        let path = failure.path.path();
        if path.starts_with("models/e226")
            || path.starts_with("forest/claude/infrastructure/equipment")
        {
            error!("E226: failed loading {}: {}", failure.path, failure.error);
        }
    }
    outlets.0 = [None; 2];
    let [right, left] = pool.hands;
    // Do not defer visibility on a switch. Clear the old instance even
    // when the new one or one of its gloves is still loading.
    let mut show = |selected: Option<Entity>, bilateral: bool| {
        let mut set = |root, on| {
            if let Ok(mut v) = visibility.get_mut(root) {
                v.set_if_neq(if on {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        };
        for &(_, root) in &pool.tools {
            set(root, selected == Some(root));
        }
        set(right, selected.is_some());
        set(left, bilateral);
    };
    if !frame.equipped || frame.id == "atem" {
        show(None, false);
        if frame.equipped {
            // Centre of the lower visor seal, relative to the Camera node
            // in both host.glb and guest.glb (neither has a Mouth node).
            outlets.0[0] = Some(frame.eye.transform_point(Vec3::new(0., -0.1298, -0.0406)));
        }
        return;
    }
    let Some(&(_, tool_root)) = pool.tools.iter().find(|(id, _)| *id == frame.id) else {
        show(None, false);
        return;
    };
    let ready = |e| {
        rigs.get(e)
            .ok()
            .filter(|(_, scene)| assets.is_loaded_with_dependencies(scene.0.id()))
            .map(|(rig, _)| rig)
    };
    let Some(tool) = ready(tool_root) else {
        show(None, false);
        return;
    };
    let bilateral = tool.grips[1].is_some();
    let gloves = pool.hands.map(ready);
    if gloves[0].is_none() || (bilateral && gloves[1].is_none()) {
        show(None, false);
        return;
    }
    let mount = placement(&frame, tool.tips);
    if mount.scale.x <= 0. {
        show(None, false);
        return;
    }
    show(Some(tool_root), bilateral);
    *transforms.get_mut(tool_root).unwrap() = mount;
    outlets.0 = tool
        .tips
        .map(|point| point.map(|p| mount.transform_point(p)));

    // E226 visible striker travels with the right glove, never the left stone.
    // The effect remains on the fixed contact edge. See models/animation.rs.
    let stock = frame.id == "feuerstock";
    let pressure = if stock && frame.active {
        1. - ((frame.age - 0.035) / 0.145).clamp(0., 1.)
    } else {
        0.
    };
    let travel = -0.083 * pressure;
    if let Some(strike) = tool.strike {
        transforms.get_mut(strike).unwrap().translation.x = travel;
    }
    if frame.id == "feuerzeug"
        && let Some(dial) = tool.dial
    {
        let t = if frame.active {
            (frame.age / 0.35).min(1.)
        } else {
            0.
        };
        transforms.get_mut(dial).unwrap().rotation = Quat::from_rotation_x(2.2 * t * (2. - t));
    }

    for (i, glove) in gloves.into_iter().enumerate() {
        let (Some(grip), Some(glove)) = (tool.grips[i], glove) else {
            continue;
        };
        let side = if i == 0 { 1. } else { -1. };
        let stone = stock && i == 1;
        let pad = if stone {
            Vec3::new(-0.042, -0.042, 0.008)
        } else if frame.id == "doppel_unkrautbrenner" && i == 1 {
            Vec3::new(-0.010, -0.046, 0.012)
        } else {
            let radius = match frame.id {
                "feuerstock" => 0.038,
                "feuerzeug" | "sturmfeuerzeug" => 0.028,
                _ => 0.009,
            };
            Vec3::new(
                side * radius + if i == 0 { travel } else { 0. },
                if i == 0 { -0.036 } else { -0.060 },
                0.016,
            )
        };
        let mut hand = mount;
        // Preserve the actual authored glove grip origin (zero in the
        // current GLBs), rather than moving the skinned mesh independently.
        hand.translation = mount.transform_point(grip + pad - glove.grips[i].unwrap());
        *transforms.get_mut(pool.hands[i]).unwrap() = hand;
        let curl = if stone {
            0.28 + 0.12 * pressure
        } else if matches!(frame.id, "feuerstock" | "feuerzeug" | "sturmfeuerzeug") {
            0.46 + 0.10 * pressure
        } else {
            0.52
        };
        // Settle from a slightly open grip into the authored closed pose.
        let curl = if frame.active && !frame.reduced && !stock {
            curl - 0.06 * (1. - frame.age / 0.12).max(0.)
        } else {
            curl
        };
        for &(joint, factor) in &glove.fingers {
            if let Ok(mut finger) = transforms.get_mut(joint) {
                finger.rotation = Quat::from_rotation_y(-side * curl * factor);
            }
        }
    }
}
