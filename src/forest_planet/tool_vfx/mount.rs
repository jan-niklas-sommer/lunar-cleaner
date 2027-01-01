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
    /// Joint, share of the curl, separate trigger finger.
    fingers: Vec<(Entity, f32, bool)>,
    strike: Option<Entity>,
    dial: Option<Entity>,
}

/// Read-only exact current visible original rig. The global wrapper also
/// checks its actual published MountedToolRead; this never installs a mount.
pub(crate) fn actual_mounted_root(world:&World,id:&str)->Option<Entity>{
    let root=world.get_resource::<Pool>()?.tools.iter().find(|(name,_)|*name==id)?.1;
    if world.get::<Name>(root)?.as_str()!=id||world.get::<Rig>(root)?.tips[0].is_none()
        ||world.get::<Visibility>(root)!=Some(&Visibility::Inherited)
        ||!world.get::<InheritedVisibility>(root)?.get(){return None;}
    let handle=&world.get::<WorldAssetRoot>(root)?.0;
    let instance=world.get::<bevy::world_serialization::WorldInstance>(root)?;
    let spawner=world.get_resource::<bevy::world_serialization::WorldInstanceSpawner>()?;
    if !spawner.instance_is_ready(**instance){return None;}
    let server=world.get_resource::<AssetServer>()?;
    let path=server.get_path(handle.id())?;
    let expected=format!("models/e226/{id}_lod0.glb");
    (server.is_loaded_with_dependencies(handle.id())&&path.source().as_str().is_none()
        &&path.path()==std::path::Path::new(&expected)&&path.label()==Some("Scene0")).then_some(root)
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
    // Author's latest winter-figure production aliases from 1e0cb67b.
    let hands = ["hand_r", "hand_l"].map(|id| slot(id, format!("models/player/{id}.glb")));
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
                rig.fingers.push((
                    entity,
                    if key.ends_with("_Tip") { 0.76 } else { 1. },
                    key.starts_with("Joint_Finger_1"),
                ));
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

fn safe_release_scale(target:f32,previous:f32,dt:f32)->f32{
    // Pull in instantly to avoid a newly close receiver. Only ease the
    // return outward; every intermediate mount is inside the current proof.
    if !previous.is_finite()||previous<=0.||!dt.is_finite()||dt<0.{return target;}
    target.min(previous+(3.0*dt.min(0.10)).min(0.045))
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
    time:Res<Time>,mut scale_history:Local<Option<(&'static str,f32)>>,
) {
    let previous=scale_history.take();
    for failure in failures.read() {
        let path = failure.path.path();
        if path.starts_with("models/e226") || path.starts_with("models/player") {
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
    let mut mount = placement(&frame, tool.tips);
    if let Some((_,old))=previous.filter(|(id,_)|*id==frame.id){
        let target=mount.scale.x;
        if target>0.&&!frame.reduced{
            let scale=safe_release_scale(target,old,time.delta_secs());
            mount.translation=frame.eye.translation+(mount.translation-frame.eye.translation)*(scale/target);
            mount.scale=Vec3::splat(scale);
        }
    }
    if mount.scale.x <= 0. {
        show(None, false);
        return;
    }
    *scale_history=Some((frame.id,mount.scale.x));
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
        let lighter = matches!(frame.id, "feuerzeug" | "sturmfeuerzeug");
        // The glove closes around a vertical bar at (-side * 0.039, y, 0.008)
        // in its own space. Wide blocks rest against the leather palm instead.
        let pad = if stone {
            Vec3::new(-0.066, -0.016, -0.026)
        } else if stock {
            Vec3::new(0.057 + travel, 0.006, -0.026)
        } else if lighter {
            Vec3::new(0.047, -0.020, -0.012)
        } else if i == 0 {
            Vec3::new(0.039, -0.062, 0.010)
        } else {
            Vec3::new(-0.039, -0.056, -0.008)
        };
        let mut hand = mount;
        // Preserve the actual authored glove grip origin (zero in current
        // winter GLBs); keep the whole skinned hierarchy intact.
        hand.translation = mount.transform_point(grip + pad - glove.grips[i].unwrap());
        *transforms.get_mut(pool.hands[i]).unwrap() = hand;
        let curl = if stone || stock {
            0.30 + 0.06 * pressure
        } else if lighter {
            0.44
        } else {
            0.62
        };
        // Only the right index finger works a trigger; the pocket for the
        // other three fingers keeps holding the handle.
        let trigger = if stock || lighter || i == 1 {
            curl
        } else if frame.active {
            let squeeze = if frame.reduced {
                1.
            } else {
                (frame.age / 0.09).clamp(0., 1.)
            };
            0.36 + 0.26 * squeeze
        } else {
            0.36
        };
        for &(joint, factor, index) in &glove.fingers {
            if let Ok(mut finger) = transforms.get_mut(joint) {
                let angle = if index { trigger } else { curl };
                finger.rotation = Quat::from_rotation_y(side * angle * factor);
            }
        }
    }
}

#[cfg(test)]
mod safe_mount_scale_tests{
    use super::*;
    #[test]
    fn shrink_is_immediate_and_recovery_never_exceeds_current_safe_scale(){
        assert_eq!(safe_release_scale(0.2,1.,0.01),0.2);
        assert!((safe_release_scale(1.,0.2,0.01)-0.23).abs()<1e-6);
        assert_eq!(safe_release_scale(0.23,0.2,0.1),0.23);
        assert!((safe_release_scale(1.,0.2,0.10)-0.245).abs()<1e-6);
    }
}
