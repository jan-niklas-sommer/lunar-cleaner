//! E99 shallow breath review. Explicit new Solo volume PNG only. Position
//! a camera on untouched starter terrain, then ordinary held-tool inputs
//! pass through Outbox, host validation, BreathPlugin and real heat/ledger.
//! No accelerated energy, purchased equipment, generated cut or test money.
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        volume_view::{VolumeFineVisible, review_volume_surface_ready},
    },
    player::controller::LocalBody,
    session::{GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    tools::use_tool::{ground_target_world, tangent, travel},
};
use bevy::{math::DVec3, prelude::*};
use std::time::Instant;

#[derive(Clone, Copy)]
struct Plan {
    pose: PlayerPose,
    target: DVec3,
    start_remaining: f64,
    start_earned: f64,
    start_removed: f64,
}
#[derive(Resource, Default)]
pub(super) struct BreathReview {
    started: bool,
    plan: Option<Plan>,
    held_at: Option<Instant>,
    released_at: Option<Instant>,
    pub(super) done: bool,
    failed: bool,
    seen_active: bool,
    last_log: u32,
}
pub(super) fn install(app: &mut App, case: &str) {
    if case == "volume:breath" {
        app.init_resource::<BreathReview>();
    }
}
fn choose(world: &World) -> Result<Plan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let values = world.resource::<Balancing>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume missing")?;
    let heading = tangent(home.anchor, home.forward).ok_or("home tangent")?;
    let feet_dir = travel(home.anchor, heading, 25., grid.radius());
    let heading = tangent(feet_dir, heading).ok_or("feet tangent")?;
    // Body-relative reach is 0.5m in the bundled profile. At 1.7m eye
    // height this is the normal steep downward breathing posture.
    let range = values
        .werkzeuge
        .get("atem")
        .ok_or("breath missing")?
        .reichweite_m;
    let aim_distance = range * 0.60;
    let target = travel(feet_dir, heading, aim_distance, grid.radius());
    let feet = volume.sample(grid, feet_dir)?;
    let sample = volume.sample(grid, target)?;
    if feet.removed_m != 0.0 || sample.removed_m != 0.0 || sample.remaining_m <= 0.0 {
        return Err("review starter must be natural untouched ice".into());
    }
    let pos = feet_dir * feet.outer_radius_m;
    let eye = pos + feet_dir * values.bewegung.augenhoehe_m;
    let look = (target * sample.outer_radius_m - eye).normalize();
    let ledger = world.resource::<Ledger>();
    info!(
        "REVIEW E99 BREATH plan feet={pos:?} target={target:?} range_m={range:.3} reach_m={aim_distance:.3} initial_remaining_m={:.4} initial_removed_m3={:.6} earned={:.6}",
        sample.remaining_m,
        volume.removed_m3(),
        ledger.earned
    );
    Ok(Plan {
        pose: PlayerPose { pos, look },
        target,
        start_remaining: sample.remaining_m,
        start_earned: ledger.earned,
        start_removed: volume.removed_m3(),
    })
}
fn place(world: &mut World, plan: Plan) {
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    *world.resource_mut::<InputMode>() = InputMode::Play;
    let id = world.resource::<LocalPlayer>().0;
    if let Some(me) = world.resource_mut::<Players>().get_mut(id) {
        me.pose = plan.pose;
        me.motion.reset();
        me.using_tool = false;
        me.vehicle = None;
    }
    let epoch = world.resource::<SnapshotEpoch>().0;
    world
        .resource_mut::<LocalBody>()
        .review_snap(plan.pose, epoch);
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look: plan.pose.look,
            enabled: true,
            ..default()
        }));
}
pub(super) fn frame(world: &mut World, frame: u32) {
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || !crate::session::volume_requested()
        || frame < 20
    {
        return;
    }
    world.resource_scope(|world,mut review:Mut<BreathReview>|{
        if review.failed {return;}
        if !review.started {
            review.started=true;
            let seed=std::env::var("EISPLANET_REVIEW_SEED").ok().and_then(|v|v.parse().ok()).unwrap_or(42u64);
            if world.resource::<RoundInfo>().seed!=seed {
                if let Err(e)=crate::session::begin_new_solo(world,seed) {
                    error!("REVIEW E99 BREATH seed failed: {e}");review.failed=true;
                }
            }
            return;
        }
        if frame<40 {return;}
        if review.plan.is_none() {
            match choose(world) {
                Ok(plan)=>{place(world,plan);review.plan=Some(plan);}
                Err(e)=>{error!("REVIEW E99 BREATH placement failed: {e}");review.failed=true;return;}
            }
        }
        let plan=review.plan.unwrap();
        let id=world.resource::<LocalPlayer>().0;
        let Some(actor)=world.resource::<Players>().get(id) else {return;};
        let pose=actor.pose;
        if actor.tool!="atem" || actor.vehicle.is_some() { error!("REVIEW E99 BREATH unexpected initial tool/vehicle"); review.failed=true; return; }
        let values=world.resource::<Balancing>();
        let grid=world.resource::<PlanetGrid>();
        let ice=world.resource::<IceWorld>();
        let volume=ice.volume().unwrap();
        let sample=volume.sample(grid,plan.target).unwrap();
        let removed=(volume.removed_m3()-plan.start_removed).max(0.0);
        let earned=(world.resource::<Ledger>().earned-plan.start_earned).max(0.0);
        let target=ground_target_world(actor,values,grid,ice);
        let actual_depth=(plan.start_remaining-sample.remaining_m).max(0.0);
        let patch_world=grid.hex_at(plan.target);
        let eye=pose.pos+pose.pos.normalize()*values.bewegung.augenhoehe_m;
        let aim=(plan.target*sample.outer_radius_m-eye).normalize();
        review.seen_active|=actor.using_tool;
        if frame>=80 && review.held_at.is_none() && review.released_at.is_none() {
            review.held_at=Some(Instant::now());
            info!("REVIEW E99 BREATH normal validated UseTool held through host Outbox; no heat offer override");
        }
        // Ordinary BreathPlugin pulse cadence and energy are untouched.
        // Hold long enough to uncover the fragile 6cm starter layer, then
        // release and let actual mesh ownership settle before final review.
        if review.held_at.is_some_and(|t|t.elapsed().as_secs_f64()>=8.0) && review.released_at.is_none(){
            review.released_at=Some(Instant::now());
            info!("REVIEW E99 BREATH release actual center_depth_m={actual_depth:.4} removed_m3={removed:.8} earned={earned:.6}");
        }
        let active=review.held_at.is_some()&&review.released_at.is_none();
        let mut out=world.resource_mut::<Outbox>();
        out.push(ActionKind::Walk(WalkIntent{look:aim,enabled:true,..default()}));
        out.push(ActionKind::UseTool{active,from:eye,aim});
        let mut q=world.query::<(&VolumeFineVisible,&Visibility)>();
        let visible=q.iter(world).any(|(m,v)|m.key.hex==patch_world&&*v!=Visibility::Hidden);
        let ready=review_volume_surface_ready(world,patch_world);
        if review.released_at.is_some_and(|t|t.elapsed().as_secs_f64()>1.) && review.seen_active && removed>0.0 && earned>0.0 && actual_depth>0.0 && visible && ready {
            if !review.done { info!("REVIEW E99 BREATH PASS actual normal pulse removed_m3={removed:.8} earned={earned:.6} target_depth_m={actual_depth:.4} exact_visible={visible} field_ready={ready}"); }
            review.done=true;
        }
        if frame.saturating_sub(review.last_log)>=60 {
            review.last_log=frame;
            info!("REVIEW E99 BREATH frame={frame} active={active} actual_seen_active={} center_delta_m={actual_depth:.4} removed_m3={removed:.8} earned={earned:.6} actual_target={target:?} field_ready={ready} exact_visible={visible}",review.seen_active);
        }
    });
}
