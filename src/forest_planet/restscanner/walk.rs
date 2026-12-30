//! Read-only E247 walking probe. The historical path uses its original foot
//! clearances; the selected HD Solo path uses the same published native
//! triangle sweep, never a fallback circle for unknown HD geometry.
use super::{BODY_CLEARANCE_M, TREE_CLEARANCE_M};
use crate::{
    NativeSessionPlay, Pilot, WorldView, active_world_radius_m, arc,
    global_decor_bridge::{DecorBridgeView, GlobalDecorBridge},
    global_decor_runtime::DecorPresentationKey,
    global_map_adapter::MapPlayerPose,
    native_industry_scene::IndustryPresentation,
    native_robots::RobotPresentation,
    preview_world_support::NativeDoorWorld,
    restscanner::{route, survey::arc_m},
    native_owner_trees::{self, NativeOwnerTreeCollision},
    normal_foot_is_current, selected_hd_view, selected_station_body_world,
    replica::WorldIdentity, SessionRole, VerifiedOwnerTreeBank,
};
use bevy::{
    math::DVec3,
    prelude::{DetectChanges, World},
};

/// Re-check the actual stream each frame, but never use its advancing tick,
/// a render origin or a model LOD as a route lifetime. A change to a populated
/// dynamic obstacle owner conservatively withdraws the suggestion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stamp {
    origin: DVec3,
    radius_m: f64,
    decor: DecorPresentationKey,
    tree_prefix_m: Option<f64>,
    hd: Option<(WorldIdentity, u64)>,
    doors: Option<(NativeDoorWorld, u64)>,
    industry: Option<u32>,
    robots: Option<u32>,
}

// A route request can inspect substantially more candidate movements than a
// normal gameplay tick. Limit expensive actual sweeps independently of the
// cheap dry-walking step budget. One immutable publication throughout.
const HD_STEPS: usize = 192;
const HD_SWEEPS: usize = 256;

fn hd_scene<'a>(world: &'a World, play: &NativeSessionPlay)
    -> Option<(&'a NativeOwnerTreeCollision, WorldIdentity, DecorBridgeView)>
{
    let bridge = &play.bridge;
    if bridge.role() != SessionRole::Solo || bridge.hd_network_scene_selection().is_some()
        || bridge.hd_combined_network_terms().is_some() || bridge.local_split_selected()
        || bridge.station_solo_pending() || selected_station_body_world(bridge).is_some()
    { return None; }
    let pilot = world.get_resource::<Pilot>()?;
    let stream = world.get_resource::<crate::GlobalStreamRender>()?;
    let decor = world.get_resource::<GlobalDecorBridge>()?;
    let bank = world.get_resource::<VerifiedOwnerTreeBank>()?;
    let collision = world.get_resource::<NativeOwnerTreeCollision>()?;
    let (identity, read) = selected_hd_view(play, pilot, stream,
        Some(decor), Some(bank), Some(collision))?;
    // Same exact stationary body witness as native dispatch. No route from a
    // guessed camera position, a held/unready body, or a stale scene stamp.
    if !normal_foot_is_current(play, pilot, stream, Some(decor), Some(bank), Some(collision)) {
        return None;
    }
    Some((collision, identity, read))
}

pub(super) fn current(
    world: &World,
    play: &NativeSessionPlay,
    pose: MapPlayerPose,
    radius_m: f64,
) -> Option<Stamp> {
    let bridge = &play.bridge;
    // HD network/combined peer and parked station checks have different
    // authoritative witnesses. Do not approximate those using Solo geometry.
    if bridge.hd_network_scene_selection().is_some()
        || bridge.hd_combined_network_terms().is_some()
        || bridge.local_split_selected()
        || (bridge.hd_sandbox_world().is_some() && play.normal_tree_tag.is_none())
        || bridge.station_solo_pending()
        || selected_station_body_world(bridge).is_some()
        || play.fatal_visual
        || !play.history_ready
        || !play.snow_ready
        || bridge.fault().is_some()
        || !radius_m.is_finite()
        || radius_m <= 0.
    {
        return None;
    }
    let view = world.get_resource::<WorldView>()?;
    let pilot = world.get_resource::<Pilot>()?;
    let decor = world.get_resource::<GlobalDecorBridge>()?;
    let profile = bridge.profile().identity();
    let clearance = TREE_CLEARANCE_M.max(BODY_CLEARANCE_M);
    // Same physical scene publication as the owner. A replicated surface
    // alone does not establish that the current doors and solids are usable.
    if view.center.is_none()
        || play.object_scene_frame != Some(pilot.frame)
        || play.object_guest_session != bridge.guest_session()
        || play.object_stamp != Some(bridge.confirmed_object_read()?.presentation_stamp()?)
        || view.terrain.seed() != profile.seed
        || view.terrain.radius_m() != profile.radius_m
        || active_world_radius_m() != profile.radius_m
        || !world
            .get_resource::<crate::GlobalStreamRender>()?
            .observers_ready()
        || !decor.local_ready_current(world, pose.direction, pilot.frame, radius_m + clearance)
    {
        return None;
    }
    let hd = match play.normal_tree_tag {
        Some(tag) => Some((hd_scene(world, play)?.1, tag)),
        None => None,
    };
    Some(Stamp {
        origin: pose.direction,
        radius_m,
        decor: decor.applied_presentation()?,
        tree_prefix_m: decor.decor().owner_tree_lod0_cover_m(pose.direction),
        hd,
        doors: view
            .support
            .native_doors()
            .map(|d| (d.world(), d.revision())),
        industry: world
            .get_resource_ref::<IndustryPresentation>()
            .filter(|r| r.has_rows())
            .map(|r| r.last_changed().get()),
        robots: world
            .get_resource_ref::<RobotPresentation>()
            .filter(|r| r.has_rows())
            .map(|r| r.last_changed().get()),
    })
}

pub(super) fn plan(
    world: &World,
    play: &NativeSessionPlay,
    pose: MapPlayerPose,
    radius_m: f64,
    targets: &[DVec3],
) -> Vec<route::Leg> {
    if targets.is_empty() {
        return Vec::new();
    }
    let Some(stamp) = current(world, play, pose, radius_m) else {
        return Vec::new();
    };
    let view = world.resource::<WorldView>();
    let settings = play.bridge.runtime().settings();
    let Some(body) = play
        .controls
        .hud(&play.bridge)
        .ok()
        .and_then(|h| h.confirmed_local_pose)
    else {
        return Vec::new();
    };
    let foot = DVec3::from_array(body.foot_body);
    // Do not silently start on a different floor sharing the same bearing.
    let tolerance_m = f64::EPSILON.sqrt() * view.terrain.radius_m();
    if !body.grounded
        || !foot.is_finite()
        || view
            .support
            .walkable_ground(&view.terrain, pose.direction)
            .is_none_or(|ground| ground.distance(foot) > tolerance_m)
    {
        return Vec::new();
    }

    if stamp.hd.is_some() {
        let Some((collision, identity, read)) = hd_scene(world, play) else {
            return Vec::new();
        };
        let industry = world.get_resource::<IndustryPresentation>();
        let robots = world.get_resource::<RobotPresentation>();
        let mut sweeps = HD_SWEEPS;
        let mut blocked = |from: DVec3, to: DVec3, height: f64| -> Option<bool> {
            let distance = arc_m(pose.direction, to.try_normalize()?, view.terrain.radius_m());
            if !distance.is_finite() || distance > radius_m || sweeps == 0 {
                return Some(true);
            }
            sweeps -= 1;
            let margin = native_owner_trees::curve_margin(from, to, height, settings)?;
            // Exactly the selected Solo swept-foot query in the native entry,
            // with its real body radius and dynamic endpoint blockers. Every
            // non-Clear result (including missing geometry) rejects the leg.
            Some(collision.sweep_foot(identity, read, from, to, height, BODY_CLEARANCE_M, margin).blocked()
                || industry.is_some_and(|p| p.blocks_ground(to, BODY_CLEARANCE_M))
                || robots.is_some_and(|p| p.blocks_ground(to, BODY_CLEARANCE_M)))
        };
        // The temporary walker starts standing even if the actual player is
        // crouched. Verify that same proposed standing clearance first.
        if blocked(foot, foot, settings.stand_body_m) != Some(false) {
            return Vec::new();
        }
        // The fieldbook treats the result as a tentative suggestion, because
        // the scene can evolve after this on-demand verified sample.
        return route::plan_strict_with_budget(&view.terrain, &view.support, settings,
            pose.direction, targets, HD_STEPS, blocked);
    }

    // One bounded pass over the already published E247 woody selection.
    // Include a substep of slack at the window edge for the broad phase only.
    let trees: Vec<_> = view
        .woody
        .iter()
        .copied()
        .filter(|&q| {
            arc(q, pose.direction) <= radius_m + TREE_CLEARANCE_M + settings.max_substep_distance_m
        })
        .collect();
    let industry = world
        .get_resource::<IndustryPresentation>()
        .filter(|p| p.has_rows());
    let robots = world
        .get_resource::<RobotPresentation>()
        .filter(|p| p.has_rows());
    let blocked = |point: DVec3, dir: DVec3| {
        trees.iter().any(|&q| arc(q, dir) < TREE_CLEARANCE_M)
            || industry.is_some_and(|p| p.blocks_ground(point, BODY_CLEARANCE_M))
            || robots.is_some_and(|p| p.blocks_ground(point, BODY_CLEARANCE_M))
    };
    if blocked(foot, foot.normalize()) {
        return Vec::new();
    }
    // Only the inner prefix has a positive completeness witness. Further
    // inside the published window retain all real blockers, but classify a
    // clear result as tentative. No bend may leave that window.
    route::plan_with_obstacles(
        &view.terrain,
        &view.support,
        settings,
        pose.direction,
        targets,
        |_, to, _| {
            let Some(dir) = to.try_normalize() else {
                return Some(true);
            };
            let distance = arc_m(pose.direction, dir, view.terrain.radius_m());
            if !distance.is_finite() || distance > radius_m || blocked(to, dir) {
                return Some(true);
            }
            stamp
                .tree_prefix_m
                .filter(|&covered| distance + TREE_CLEARANCE_M <= covered)
                .map(|_| false)
        },
    )
}

/// E249's own standing witness and the same ordinary foot blockers as E247.
/// Missing extended/HD collision reads cannot grant extra reach.
pub(super) fn standing_height(
    world: &World,
    play: &NativeSessionPlay,
    body: &crate::transport::BodyPose,
) -> f64 {
    let bridge = &play.bridge;
    if play.normal_tree_tag.is_some()
        || bridge.hd_network_scene_selection().is_some()
        || bridge.hd_sandbox_world().is_some()
        || selected_station_body_world(bridge).is_some()
    {
        return 0.;
    }
    let view = world.resource::<WorldView>();
    crate::global_session_bridge::standing_scene_eye_height(
        &view.terrain,
        &view.support,
        body,
        bridge.runtime().settings().stand_body_m,
        |foot, _| {
            view.woody
                .iter()
                .any(|q| arc(*q, foot.normalize()) < TREE_CLEARANCE_M)
                || world
                    .get_resource::<IndustryPresentation>()
                    .is_some_and(|p| p.blocks_ground(foot, BODY_CLEARANCE_M))
                || world
                    .get_resource::<RobotPresentation>()
                    .is_some_and(|p| p.blocks_ground(foot, BODY_CLEARANCE_M))
        },
    )
}
