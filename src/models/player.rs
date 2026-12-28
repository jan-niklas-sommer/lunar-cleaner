//! E41: Materialisierte Winteranzüge und lokale gepolsterte Griffhände.
use super::{
    animation::ToolMotion,
    early::{ToolModelSet, ToolMount, model_spec},
    grip::{self, HandGrip, ego_origin, hand_grip, tool_arm},
    registry::{ModelFallback, ModelReady, ModelSlot},
};
use crate::{
    input::{CameraMode, InputMode},
    planet::grid::PlanetGrid,
    player::{
        avatar::Avatar,
        controller::{LocalBody, View},
        coop_gestures::{
            self as gestures, CoopSnapshot, GesturePose, HandRigMeasurement, RenderBody,
            VerifiedHandRig,
        },
        jetpack::Jetpacks,
    },
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, SnapshotEpoch, types::PlayerId},
    ui::coop_gestures::GesturePresentation,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    math::{Affine3A, DVec3, Vec3A},
    mesh::VertexAttributeValues,
    prelude::*,
    transform::TransformSystems,
    world_serialization::WorldAssetRoot,
};
use std::collections::{BTreeMap, BTreeSet};

pub fn world_slot(id: PlayerId) -> ModelSlot {
    if id == PlayerId::HOST {
        ModelSlot::new("spieler_host", "models/player/host.glb")
            .with_lod("models/player/host_lod1.glb", 9.)
            .with_lod("models/player/host_lod2.glb", 30.)
    } else {
        ModelSlot::new("spieler_gast", "models/player/guest.glb")
            .with_lod("models/player/guest_lod1.glb", 9.)
            .with_lod("models/player/guest_lod2.glb", 30.)
    }
}

/// Right hand and the player whose jacket colours it shows.
#[derive(Component)]
struct EgoHand(bool, PlayerId);

#[derive(Resource)]
struct HandFallback {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(HandFallback {
        mesh: meshes.add(Capsule3d::new(0.055, 0.09)),
        material: materials.add(Color::srgb(0.12, 0.22, 0.27)),
    });
}

fn spawn_hands(
    mut commands: Commands,
    camera: Query<Entity, With<MainCamera>>,
    existing: Query<(Entity, &EgoHand)>,
    local: Res<LocalPlayer>,
    art: Res<HandFallback>,
) {
    let Some(camera) = camera.iter().next() else {
        return;
    };
    for right in [true, false] {
        if let Some((entity, hand)) = existing.iter().find(|(_, hand)| hand.0 == right) {
            if hand.1 == local.0 {
                continue;
            }
            // Joining as guest changes the local jacket.
            commands.entity(entity).try_despawn();
        }
        let (key, path) = match (right, local.0 == PlayerId::HOST) {
            (true, true) => ("ego_hand_r", "models/player/hand_r.glb"),
            (false, true) => ("ego_hand_l", "models/player/hand_l.glb"),
            (true, false) => ("ego_hand_r", "models/player/hand_r_gast.glb"),
            (false, false) => ("ego_hand_l", "models/player/hand_l_gast.glb"),
        };
        commands
            .spawn((
                EgoHand(right, local.0),
                ModelSlot::new(key, path),
                Transform::default(),
                Visibility::Hidden,
                ChildOf(camera),
                DespawnOnExit(GameState::Playing),
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.mesh.clone()),
                MeshMaterial3d(art.material.clone()),
                Transform::from_xyz(if right { 0.05 } else { -0.05 }, -0.025, 0.03),
            ));
    }
}

/// Hands remain permanent children of the camera, so replacing a tool scene
/// cannot despawn or leave a stale hand. Tool and gloves use the same pose.
fn pose_hands(
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    motion: Res<ToolMotion>,
    packs: Option<Res<Jetpacks>>,
    prefs: Option<Res<Preferences>>,
    mut hands: Query<(&EgoHand, &mut Transform, &mut Visibility)>,
) {
    let player = players
        .get(local.0)
        .filter(|p| p.connected && p.vehicle.is_none());
    let active = *mode == InputMode::Play && *camera == CameraMode::Walk;
    for (hand, mut tr, mut visible) in &mut hands {
        let Some(player) = player.filter(|_| active) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        let side = if hand.0 { 1.0 } else { -1.0 };
        let animation = motion.pose(local.0);
        let grip = model_spec(&player.tool)
            .and_then(|spec| hand_grip(&player.tool, spec, hand.0, animation));
        if let Some(grip) = grip {
            tr.translation = ego_origin(&player.tool, animation) + animation.rotate * grip.local;
            tr.rotation = animation.rotate;
        } else {
            let thrust =
                if prefs.as_ref().is_some_and(|p| p.reduced_motion) || player.motion.grounded {
                    0.0
                } else {
                    packs
                        .as_ref()
                        .and_then(|p| p.state(local.0))
                        .map_or(0.0, |p| p.thrust)
                };
            tr.translation = Vec3::new(
                side * (0.33 - 0.022 * thrust),
                -0.48 + 0.075 * thrust,
                -0.62 + 0.018 * thrust,
            );
            tr.rotation =
                Quat::from_rotation_z(side * 0.16 * thrust) * Quat::from_rotation_x(-0.14 * thrust);
        }
    }
}

/// Relaxed three-finger glove as modelled: index, pocket and thumb.
const REST_INDEX: [f32; 2] = [-0.22, 0.10];
const REST_POCKET: [f32; 2] = [-0.14, 0.24];
const REST_THUMB: f32 = -0.80;

/// Positive angles close the glove. The index finger moves on its own, the
/// pocket carries the other three fingers and the thumb closes a grip.
fn curl_fingers(
    root: Entity,
    right: bool,
    grip: Option<HandGrip>,
    children: &Query<&Children>,
    joints: &mut Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    let side = if right { 1.0 } else { -1.0 };
    for node in children.iter_descendants(root) {
        let Ok((name, mut tr)) = joints.get_mut(node) else {
            continue;
        };
        let name = name.as_str();
        let angle = if name.starts_with("Joint_Finger_") {
            let index = name.starts_with("Joint_Finger_1");
            let tip = name.ends_with("_Tip");
            match grip {
                Some(grip) => {
                    let curl = if index { grip.index } else { grip.curl };
                    if tip { curl * 0.76 } else { curl }
                }
                None if index => REST_INDEX[usize::from(tip)],
                None => REST_POCKET[usize::from(tip)],
            }
        } else if name == "Joint_Thumb" {
            if grip.is_some() { 0. } else { REST_THUMB }
        } else {
            continue;
        };
        tr.rotation = Quat::from_rotation_y(side * angle);
    }
}

fn pose_fingers(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    motion: Res<ToolMotion>,
    roots: Query<(Entity, &EgoHand)>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    let Some(player) = players.get(local.0) else {
        return;
    };
    for (entity, hand) in &roots {
        let grip = model_spec(&player.tool)
            .and_then(|spec| hand_grip(&player.tool, spec, hand.0, motion.pose(local.0)));
        curl_fingers(entity, hand.0, grip, &children, &mut joints);
    }
}

/// World actors carry props in front of their torso using padded two-bone
/// arm poses. Both view and prop use the same smoothed Avatar transform.
fn pose_partner_grips(
    players: Res<Players>,
    motion: Res<ToolMotion>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), Without<Avatar>>,
    avatars: Query<(Entity, &Avatar, &AbsolutePosition, &Transform), Without<ToolMount>>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), (Without<Avatar>, Without<ToolMount>)>,
) {
    for (root, avatar, body_pos, body) in &avatars {
        let Some(player) = players.get(avatar.player) else {
            continue;
        };
        let prop = mounts
            .iter()
            .find(|(m, _, _)| !m.ego && m.player == avatar.player && m.key == player.tool);
        let spec = model_spec(&player.tool);
        let anim = motion.pose(avatar.player);
        for right in [true, false] {
            let side = if right { "R" } else { "L" };
            let grip = spec.and_then(|s| hand_grip(&player.tool, s, right, anim));
            let (arm, held) = if let Some(((_, prop_pos, tool), grip)) = prop.zip(grip) {
                let relative = body.rotation.inverse() * tool.rotation;
                let origin = body.rotation.inverse() * (prop_pos.0 - body_pos.0).as_vec3();
                (
                    Some(tool_arm(right, origin + relative * grip.local, relative)),
                    Some(grip),
                )
            } else {
                (None, None)
            };
            let shoulder_name = format!("Joint_Shoulder_{side}");
            let elbow_name = format!("Joint_Elbow_{side}");
            let hand_name = format!("Joint_Hand_{side}");
            let mut hand_root = None;
            for entity in children.iter_descendants(root) {
                let Ok((name, mut tr)) = joints.get_mut(entity) else {
                    continue;
                };
                if name.as_str() == shoulder_name {
                    if let Some(a) = arm {
                        tr.rotation = a.shoulder;
                    }
                } else if name.as_str() == elbow_name {
                    if let Some(a) = arm {
                        tr.rotation = a.elbow;
                    }
                } else if name.as_str() == hand_name {
                    tr.rotation = arm
                        .map_or(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), |a| {
                            a.hand
                        });
                    tr.translation = arm.map_or(grip::LOWER, |a| a.hand_at);
                    hand_root = Some(entity);
                }
            }
            if let Some(root) = hand_root {
                curl_fingers(root, right, held, &children, &mut joints);
            }
        }
    }
}

// A ModelReady slot may contain a hidden pending import. Inspect only the
// actually installed visible WorldAssetRoot. Cache is keyed by its Entity,
// so fallback or a replacement never receives a stale rig verification.
#[derive(Clone, Copy)]
struct GestureRig {
    permit: VerifiedHandRig,
    shoulder: Entity,
    elbow: Entity,
    wrist: Entity,
}
#[derive(Default)]
struct RigCache {
    world: BTreeMap<Entity, Option<GestureRig>>,
    ego: BTreeMap<Entity, Option<Entity>>,
}
type NodeRead<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static Name>,
        &'static Transform,
        Option<&'static ChildOf>,
        Option<&'static Mesh3d>,
    ),
    (
        Without<Avatar>,
        Without<EgoHand>,
        Without<MainCamera>,
        Without<ToolMount>,
    ),
>;
type JointWrite<'w, 's> = Query<
    'w,
    's,
    (&'static Name, &'static mut Transform),
    (
        Without<Avatar>,
        Without<EgoHand>,
        Without<MainCamera>,
        Without<ToolMount>,
    ),
>;
fn named(
    root: Entity,
    wanted: &str,
    children: &Query<&Children>,
    nodes: &NodeRead,
) -> Option<Entity> {
    let mut found = children.iter_descendants(root).filter(|e| {
        nodes
            .get(*e)
            .ok()
            .and_then(|(name, ..)| name)
            .is_some_and(|n| n.as_str() == wanted)
    });
    let node = found.next()?;
    found.next().is_none().then_some(node)
}
fn import_child(
    root: Entity,
    children: &Query<&Children>,
    imports: &Query<&Visibility, With<WorldAssetRoot>>,
) -> Option<Entity> {
    let mut active = children
        .get(root)
        .ok()?
        .into_iter()
        .copied()
        .filter(|e| imports.get(*e).is_ok_and(|v| *v != Visibility::Hidden));
    let id = active.next()?;
    active.next().is_none().then_some(id)
}
/// Local transform chain relative to the actual hand root (excluded). The
/// established opened finger pose is identity; all other GLB mesh/object
/// transforms and the untouched thumb are read exactly as loaded.
fn local_affine(
    root: Entity,
    mut node: Entity,
    nodes: &NodeRead,
    open: bool,
) -> Option<(Affine3A, bool)> {
    let mut transform = Affine3A::IDENTITY;
    let mut palm = false;
    for _ in 0..24 {
        if node == root {
            return Some((transform, palm));
        }
        let (name, tr, parent, _) = nodes.get(node).ok()?;
        let mut tr = *tr;
        if let Some(name) = name {
            palm |= name.as_str() == "Palm";
            if open && name.as_str().starts_with("Joint_Finger_") {
                tr.rotation = Quat::IDENTITY;
            }
        }
        transform = tr.compute_affine() * transform;
        node = parent?.parent();
    }
    None
}
fn measure_palm(
    root: Entity,
    children: &Query<&Children>,
    nodes: &NodeRead,
    meshes: &Assets<Mesh>,
) -> Option<(DVec3, f64)> {
    let (_, normal) = gestures::measured_palm();
    let mut best = None::<(f64, DVec3)>;
    let mut others = f64::NEG_INFINITY;
    let mut present = 0;
    for node in children.iter_descendants(root) {
        let Ok((_, _, _, Some(handle))) = nodes.get(node) else {
            continue;
        };
        let mesh = meshes.get(&handle.0)?;
        let VertexAttributeValues::Float32x3(vertices) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
        else {
            return None;
        };
        let (local, is_palm) = local_affine(root, node, nodes, true)?;
        for p in vertices {
            let p = local.transform_point3(Vec3::from_array(*p)).as_dvec3();
            if !p.is_finite() {
                return None;
            }
            let d = p.dot(normal);
            if is_palm {
                if best.is_none_or(|(old, _)| d > old) {
                    best = Some((d, p));
                }
            } else {
                others = others.max(d);
            }
        }
        present += 1;
    }
    let (d, p) = best?;
    // Native glove is not just a single isolated palm triangle. Actual
    // cuff/finger/thumb meshes must also be loaded and strictly behind it.
    (present >= 5 && others.is_finite()).then_some((p, d - others))
}
fn near_identity(a: Affine3A) -> bool {
    a.translation.length() < 1e-4
        && (a.matrix3.x_axis - Vec3A::X).length() < 1e-4
        && (a.matrix3.y_axis - Vec3A::Y).length() < 1e-4
        && (a.matrix3.z_axis - Vec3A::Z).length() < 1e-4
}
fn measure_world(
    slot: Entity,
    active: Entity,
    children: &Query<&Children>,
    nodes: &NodeRead,
    meshes: &Assets<Mesh>,
) -> Option<GestureRig> {
    let shoulder = named(active, "Joint_Shoulder_R", children, nodes)?;
    let elbow = named(active, "Joint_Elbow_R", children, nodes)?;
    let wrist = named(active, "Joint_Hand_R", children, nodes)?;
    let (_, st, sp, _) = nodes.get(shoulder).ok()?;
    let (_, et, ep, _) = nodes.get(elbow).ok()?;
    let (_, wt, wp, _) = nodes.get(wrist).ok()?;
    // Check true actual hierarchy (including imported scene wrappers), not
    // merely coincident world transforms on mismatched rig nodes.
    let (parent, _) = local_affine(slot, sp?.parent(), nodes, false)?;
    if !near_identity(parent)
        || ep?.parent() != shoulder
        || wp?.parent() != elbow
        || [st, et, wt]
            .iter()
            .any(|tr| tr.scale.distance(Vec3::ONE) > 1e-4)
    {
        return None;
    }
    let (support, clearance) = measure_palm(wrist, children, nodes, meshes)?;
    let (_, normal) = gestures::measured_palm();
    let permit = VerifiedHandRig::from_loaded(HandRigMeasurement {
        shoulder: st.translation,
        elbow_child: et.translation,
        wrist_child: grip::hand_rest_translation(true, wt),
        palm_support: support,
        support_normal: normal,
        other_mesh_clearance_m: clearance,
    })?;
    Some(GestureRig {
        permit,
        shoulder,
        elbow,
        wrist,
    })
}
fn measure_ego(
    slot: Entity,
    active: Entity,
    children: &Query<&Children>,
    nodes: &NodeRead,
    meshes: &Assets<Mesh>,
) -> Option<Entity> {
    let grip = named(active, "Grip_R", children, nodes)?;
    let (basis, _) = local_affine(slot, grip, nodes, false)?;
    let (support, clearance) = measure_palm(grip, children, nodes, meshes)?;
    let (want, _) = gestures::measured_palm();
    (near_identity(basis) && support.distance(want) < 0.001 && clearance > 0.004).then_some(grip)
}
fn blend_arm(r: GestureRig, p: GesturePose, joints: &mut JointWrite, children: &Query<&Children>) {
    for (id, target) in [
        (r.shoulder, p.arm.shoulder),
        (r.elbow, p.arm.elbow),
        (r.wrist, p.arm.hand),
    ] {
        if let Ok((_, mut tr)) = joints.get_mut(id) {
            tr.rotation = tr.rotation.slerp(target, p.blend);
            if id == r.wrist {
                tr.translation = tr.translation.lerp(p.arm.hand_at, p.blend);
            }
        }
    }
    open_fingers(r.wrist, p, children, joints);
}
fn open_fingers(
    root: Entity,
    p: GesturePose,
    children: &Query<&Children>,
    joints: &mut JointWrite,
) {
    if !p.open_fingers {
        return;
    }
    for node in children.iter_descendants(root) {
        if let Ok((name, mut tr)) = joints.get_mut(node)
            && name.as_str().starts_with("Joint_Finger_")
        {
            tr.rotation = tr.rotation.slerp(Quat::IDENTITY, p.blend);
        }
    }
}
fn pose_coop_gestures(
    view: Option<Res<GesturePresentation>>,
    snapshot: Option<Res<CoopSnapshot>>,
    epoch: Res<SnapshotEpoch>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    body: Res<LocalBody>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    avatars: Query<(Entity, &Avatar, &AbsolutePosition, &Transform, &Visibility), With<ModelReady>>,
    mut hands: Query<
        (Entity, &EgoHand, &mut Transform, &Visibility),
        (
            With<ModelReady>,
            Without<Avatar>,
            Without<MainCamera>,
            Without<ToolMount>,
        ),
    >,
    camera: Query<
        &Transform,
        (
            With<MainCamera>,
            Without<Avatar>,
            Without<EgoHand>,
            Without<ToolMount>,
        ),
    >,
    children: Query<&Children>,
    imports: Query<&Visibility, With<WorldAssetRoot>>,
    meshes: Res<Assets<Mesh>>,
    mut nodes: ParamSet<(NodeRead, JointWrite)>,
    mut cache: Local<RigCache>,
) {
    let (Some(view), Some(snapshot)) = (view, snapshot) else {
        return;
    };
    let active = snapshot.high_five.is_some() || !snapshot.waves.is_empty();
    if !active {
        return;
    } // normal pose systems already restored baseline this frame
    let mut used_world = BTreeSet::new();
    let mut used_ego = BTreeSet::new();
    let mut local_rig = None;
    let mut world_plans = Vec::new();
    {
        let read = nodes.p0();
        for (root, avatar, pos, transform, visible) in &avatars {
            let Some(import) = import_child(root, &children, &imports) else {
                continue;
            };
            used_world.insert(import);
            let rig = *cache
                .world
                .entry(import)
                .or_insert_with(|| measure_world(root, import, &children, &read, &meshes));
            let Some(rig) = rig else {
                continue;
            };
            if avatar.player == local.0 {
                local_rig = Some(rig.permit);
            }
            if *visible == Visibility::Hidden {
                continue;
            }
            let Some(player) = players.get(avatar.player) else {
                continue;
            };
            let render = RenderBody {
                absolute_position: pos.0,
                rotation: transform.rotation,
            };
            if let Some(pose) = view.pose(epoch.0, &snapshot, player, render, rig.permit) {
                world_plans.push((rig, pose));
            }
        }
    }
    cache.world.retain(|id, _| used_world.contains(id));
    for (rig, pose) in world_plans {
        blend_arm(rig, pose, &mut nodes.p1(), &children);
    }
    // The local first-person hand is a genuine existing camera-child GLB.
    // Hidden body slot supplies its independently verified actual world rig.
    let (Some(rig), Some(player), Some(own_pose), Ok(camera)) = (
        local_rig,
        players.get(local.0),
        body.pose(grid.radius()),
        camera.single(),
    ) else {
        return;
    };
    let upright = View::new(own_pose.pos, own_pose.look, DVec3::ZERO);
    let render = RenderBody {
        absolute_position: own_pose.pos,
        rotation: View {
            pitch: 0.,
            ..upright
        }
        .rotation(),
    };
    let Some(pose) = view.pose(epoch.0, &snapshot, player, render, rig) else {
        return;
    };
    let Some(target) = gestures::ego_hand_transform(
        render,
        pose,
        origin.absolute(camera.translation),
        camera.rotation,
        rig,
    ) else {
        return;
    };
    let mut finger_plans = Vec::new();
    {
        let read = nodes.p0();
        for (root, side, mut tr, visible) in &mut hands {
            if !side.0 || *visible == Visibility::Hidden {
                continue;
            }
            let Some(import) = import_child(root, &children, &imports) else {
                continue;
            };
            used_ego.insert(import);
            let hand = *cache
                .ego
                .entry(import)
                .or_insert_with(|| measure_ego(root, import, &children, &read, &meshes));
            if let Some(hand) = hand {
                tr.translation = tr.translation.lerp(target.translation, pose.blend);
                tr.rotation = tr.rotation.slerp(target.rotation, pose.blend);
                finger_plans.push(hand);
            }
        }
    }
    cache.ego.retain(|id, _| used_ego.contains(id));
    for hand in finger_plans {
        open_fingers(hand, pose, &children, &mut nodes.p1());
    }
}
pub struct PlayerModelsPlugin;
impl Plugin for PlayerModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, spawn_hands.run_if(in_state(GameState::Playing)))
            .add_systems(
                PostUpdate,
                (
                    pose_hands,
                    pose_fingers,
                    pose_partner_grips,
                    pose_coop_gestures,
                )
                    .chain()
                    .after(ToolModelSet)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
