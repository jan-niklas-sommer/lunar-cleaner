//! E110 opt-in native review, isolated Solo only. Select an actual generated,
//! uniform column and expose the requested layer using the checked volume
//! transaction. Prep is separately logged and NEVER treated as a sound event.
//! The sample uses the ordinary player action/heat/receipt/mixer path.
use crate::{
    audio::{ice_layers::ConfirmedLayerEvents, mixer::AudioMeters},
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    input::CameraMode,
    planet::{
        depth_store::{Baseline, Column, DepthCell},
        excavation::{VolumeHit, melt_cell},
        grid::PlanetGrid,
        ice::IceWorld,
        patch::{Outline, PatchKey, Rows},
        volume_round::VolumeRound,
    },
    player::controller::LocalBody,
    session::{GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    tools::{
        thermal::ThermalHit,
        use_tool::{ground_target_world, travel},
    },
};
use bevy::{
    audio::{AudioSink, AudioSinkPlayback, SpatialAudioSink},
    math::DVec3,
    prelude::*,
};
use std::collections::BTreeSet;

#[path = "review_ice_mix.rs"]
mod pair;
#[path = "review_ice_forest.rs"]
mod forest;

// Optional process-capture handshake. A native review without external
// capture remains usable, but a requested PCM run never starts the measured
// actions before the exact game-process loopback stream is recording.
fn capture_ready() -> bool {
    std::env::var_os("EISPLANET_REVIEW_AUDIO_READY")
        .is_none_or(|path| std::path::Path::new(&path).is_file())
}

const RADIUS: f64 = 1.15;
#[derive(Clone, Debug)]
struct Plan {
    center: DVec3,
    feet: DVec3,
    col: Column,
    hex: HexId,
    count: u64,
    area: f64,
    material: MaterialId,
}
#[derive(Resource, Default)]
struct Review {
    started: bool,
    failed: bool,
    plan: Option<Plan>,
    ready_at: f64,
    ready_frame: u32,
    sent_buy: bool,
    started_at: Option<f64>,
    released: bool,
    final_log: bool,
    before_m3: f64,
    before_earned: f64,
    last_seq: Option<u64>,
    contacts: u32,
    voices: BTreeSet<String>,
    last_log: u32,
}
pub(crate) fn install(app: &mut App, case: &str) {
    if case == "ice-sound:forest" { forest::install(app); return; }
    if case.starts_with("ice-sound:mix-") {
        pair::install(app, case);
        return;
    }
    if case.starts_with("ice-sound:") {
        app.init_resource::<Review>();
    }
}
fn requested(case: &str) -> Option<MaterialId> {
    let key = case.strip_prefix("ice-sound:")?;
    match key {
        "snow" => Some(MaterialId::Snow),
        "glacier" => Some(MaterialId::Glacier),
        "crystal" => Some(MaterialId::Crystal),
        _ => None,
    }
}
fn tool(material: MaterialId) -> &'static str {
    match material {
        MaterialId::Snow => "atem",
        // Same lightweight continuous garden flame for the two hard layers.
        // Weak crystal heating is real; never accelerate the measured action.
        _ => "sturmfeuerzeug",
    }
}
fn candidate(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    center: DVec3,
    material: MaterialId,
) -> Option<Plan> {
    let baseline = volume.strata.baseline(grid, &volume.relief);
    let at = volume.excavation.sample_at(grid, &baseline, center).ok()?;
    let hex = at.key.hex;
    let col = at.baseline;
    if at.cell != DepthCell::UNCHANGED
        || !col.layers().iter().any(|l| {
            l.material == material as u8
                && l.depth_mm
                    >= match material {
                        MaterialId::Snow => 90,
                        MaterialId::Glacier => 500,
                        _ => 40,
                    }
        })
    {
        return None;
    }
    let relief = volume.relief.sample(center)?;
    if relief.normal.dot(center) < 0.98
        || relief.ground_radius_m
            < grid.radius() + volume.profile.strata.relief.kueste_hoehe_m + 0.5
        || center.distance(volume.relief.start_direction()) * grid.radius()
            < volume.profile.strata.relief.start_korridor_radius_m
                + volume.profile.strata.relief.start_uebergang_m
                + 4.0
    {
        return None;
    }
    let tangent = center.any_orthonormal_vector();
    let side = center.cross(tangent);
    for heading in [tangent, -tangent, side, -side] {
        let d = travel(center, heading, RADIUS, grid.radius());
        if grid.hex_at(d) != hex || volume.strata.column_at(&volume.relief, d) != col {
            return None;
        }
    }
    let outline = Outline::disc(center, RADIUS, grid.radius())?;
    let rows = Rows::of_hex(grid, hex);
    let mut count = 0u64;
    let mut valid = true;
    for h in outline.hexes(grid) {
        let other;
        let raster = if h == hex {
            &rows
        } else {
            other = Rows::of_hex(grid, h);
            &other
        };
        for piece in outline.raster(grid, h, raster) {
            piece.for_each_patch(None, |x, y, bits| {
                if !valid {
                    return;
                }
                if h != hex && bits.iter().any(|&b| b != 0) {
                    valid = false;
                    return;
                }
                let key = PatchKey { hex: h, x, y };
                for (cy, &row) in bits.iter().enumerate() {
                    let mut row = row;
                    while row != 0 {
                        let cx = row.trailing_zeros() as u8;
                        row &= row - 1;
                        count += 1;
                        if baseline.column(key, cx, cy as u8) != col {
                            valid = false;
                            return;
                        }
                    }
                }
            });
        }
    }
    if !valid || count == 0 || rows.cells() == 0 {
        return None;
    }
    let feet = travel(
        center,
        tangent,
        if material == MaterialId::Snow {
            0.30
        } else {
            0.73
        },
        grid.radius(),
    );
    Some(Plan {
        center,
        feet,
        col,
        hex,
        count,
        area: grid.area_m2(hex) / rows.cells() as f64,
        material,
    })
}
fn choose(world: &World, material: MaterialId) -> Option<Plan> {
    let grid = world.resource::<PlanetGrid>();
    let volume = world.resource::<IceWorld>().volume()?;
    // Coarse deterministic field centers and a few local offsets only.
    // Rare crystal is selected from actual generated geology.
    for h in grid.ids() {
        let d = grid.center(h);
        let c = volume.strata.column_at(&volume.relief, d);
        if !c.layers().iter().any(|l| l.material == material as u8) {
            continue;
        }
        let u = d.any_orthonormal_vector();
        let v = d.cross(u);
        for (x, y) in [
            (0., 0.),
            (2., 0.),
            (-2., 0.),
            (0., 2.),
            (0., -2.),
            (2., 2.),
            (-2., -2.),
        ] {
            let at = travel(travel(d, u, x, grid.radius()), v, y, grid.radius());
            if let Some(plan) = candidate(grid, volume, at, material) {
                return Some(plan);
            }
        }
    }
    None
}
fn prepare(world: &mut World, p: &Plan) -> Result<(), String> {
    let wanted: u32 = p
        .col
        .layers()
        .iter()
        .rev()
        .take_while(|l| l.material != p.material as u8)
        .map(|l| l.depth_mm)
        .sum();
    if wanted > 0 {
        let thermal = {
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("missing volume")?;
            let rules = v.rules.for_cell_area(p.area)?;
            let family = ToolFamily::Plasma; // accelerated setup only
            let removed = |u| {
                melt_cell(&p.col, DepthCell::UNCHANGED, family, u, &rules)
                    .map(|r| r.next.removed_mm)
                    .map_err(|e| e.to_string())
            };
            let mut hi = 1u64;
            while removed(hi)? < wanted {
                hi = hi.checked_mul(2).ok_or("prep overflow")?;
            }
            let mut lo = 0u64;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if removed(mid)? < wanted {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            if removed(lo)? != wanted {
                return Err("no exact integer millimetre prep".into());
            }
            ThermalHit {
                family,
                energy_uj: lo.checked_mul(p.count).ok_or("disc prep overflow")?,
            }
        };
        world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>| {
            let grid=world.resource::<PlanetGrid>();
            let values=world.resource::<Balancing>();
            let v=ice.volume_mut().ok_or("missing prep volume")?;
            // No TickVolume mutation: prep is not a measured gameplay event.
            let h=VolumeHit{surface:SurfaceHit{cause:Cause::Dev,shape:HitShape::Disc{center:p.center,radius_m:RADIUS},
                max_area_m2:None,thermal:Some(thermal)},thermal};
            let before=ledger.earned;
            let (r,receipt)=v.process(grid,values,&mut ledger,&[h])?;
            info!("ICE_REVIEW_PREP accelerated=true hex={} cells={} remove_mm={} energy_uj={} deltas={} receipt={:?} earned_delta={:.9}",
                p.hex.0,p.count,wanted,thermal.energy_uj,r.deltas.len(),receipt.as_ref().map(|r|r.seq),ledger.earned-before);
            if receipt.is_none(){return Err("prep removed no mass".into());}
            Ok::<(),String>(())
        }))?;
    }
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("missing prepared volume")?;
    let baseline = v.strata.baseline(grid, &v.relief);
    for direction in [p.center, p.feet] {
        let c = v.excavation.sample_at(grid, &baseline, direction)?;
        if c.cell.removed_mm != wanted || c.exposed() != Some(p.material) {
            return Err(format!("wrong actual prepared material: {:?}", c.exposed()));
        }
    }
    info!(
        "ICE_REVIEW_PREPARED seed={} material={} hex={} cells={} actual_layers={:?}",
        v.profile.seed.0,
        p.material.key(),
        p.hex.0,
        p.count,
        p.col.layers()
    );
    Ok(())
}

/// E100 headless emitter QA reuses the actual E110 generated material
/// selection and checked accelerated upper-layer preparation. No new
/// generator/thermal path and no additional production entry point.
#[cfg(test)]
pub(crate) fn e100_raster_qa_prepare(
    world: &mut World,
    material: MaterialId,
) -> Result<(DVec3, DVec3), String> {
    let p = choose(world, material).ok_or("no actual uniform generated material column")?;
    prepare(world, &p)?;
    Ok((p.center, p.feet))
}

fn place(world: &mut World, p: &Plan) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("missing volume")?;
    let feet = p.feet * v.outer_radius(grid, p.feet).ok_or("missing feet support")?;
    let target = p.center
        * v.outer_radius(grid, p.center)
            .ok_or("missing target support")?;
    let eye = feet + p.feet * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let pose = PlayerPose {
        pos: feet,
        look: (target - eye).normalize(),
    };
    let id = world.resource::<LocalPlayer>().0;
    if let Some(me) = world.resource_mut::<Players>().get_mut(id) {
        me.pose = pose;
        me.motion.reset();
        me.using_tool = false;
        me.vehicle = None;
    }
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    Ok(())
}
fn actual_action(world: &mut World, p: &Plan, active: bool) -> Result<(), String> {
    let id = world.resource::<LocalPlayer>().0;
    let player = world
        .resource::<Players>()
        .get(id)
        .ok_or("missing player")?;
    let feet = player.pose.pos;
    let eye = feet + feet.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("missing volume")?;
    let target = p.center
        * v.outer_radius(grid, p.center)
            .ok_or("missing actual target")?;
    let aim = (target - eye).normalize();
    world.resource_mut::<Outbox>().push(ActionKind::UseTool {
        active,
        from: eye,
        aim,
    });
    Ok(())
}
fn observe(world: &mut World, r: &mut Review, p: &Plan, frame: u32) {
    // Actual mixer sink (not a request or WAV preview). Include concurrent
    // normal tool, hiss, payment and ambience voices for exact mix evidence.
    let mut new = Vec::new();
    let mut q = world.query::<(&Name, Option<&SpatialAudioSink>, Option<&AudioSink>)>();
    for (name, spatial, flat) in q.iter(world) {
        let n = name.as_str();
        let playback = spatial
            .map(|s| {
                (
                    s.volume(),
                    s.speed(),
                    s.position(),
                    (s.is_paused() || s.is_muted()),
                )
            })
            .or_else(|| {
                flat.map(|s| {
                    (
                        s.volume(),
                        s.speed(),
                        s.position(),
                        (s.is_paused() || s.is_muted()),
                    )
                })
            });
        if let Some((gain, speed, position, paused)) = playback {
            if n.starts_with("Audio audio/")
                && !paused
                && position.as_secs_f64() > 0.0
                && gain.to_linear() > 0.0
                && r.voices.insert(n.into())
            {
                new.push((
                    n.to_owned(),
                    gain.to_linear(),
                    speed,
                    position.as_secs_f64(),
                ));
            }
        }
    }
    for (n, gain, speed, pos) in new {
        info!(
            "ICE_REVIEW_LIVE_SINK frame={frame} {n} gain={gain:.6} speed={speed:.4} position_s={pos:.4}"
        );
    }
    let events = world.resource::<ConfirmedLayerEvents>();
    if let Some(seq) = events.seq.filter(|s| Some(*s) != r.last_seq) {
        r.last_seq = Some(seq);
        for c in &events.contacts {
            if c.cause == Cause::Player(world.resource::<LocalPlayer>().0)
                && c.material == p.material
                && c.direct_m3 > 0.
            {
                if r.contacts == 0 {
                    info!(
                        "ICE_REVIEW_ACTUAL_CONTACT seq={seq} material={} direct_m3={:.9} patch_m3={:.9} source={:?}",
                        c.material.key(),
                        c.direct_m3,
                        c.patch_m3,
                        c.position
                    );
                }
                r.contacts += 1;
            }
        }
    }
    if frame.saturating_sub(r.last_log) >= 90 {
        r.last_log = frame;
        let v = world.resource::<IceWorld>().volume().unwrap();
        let player = world
            .resource::<Players>()
            .get(world.resource::<LocalPlayer>().0)
            .unwrap();
        let aim = ground_target_world(
            player,
            world.resource::<Balancing>(),
            world.resource::<PlanetGrid>(),
            world.resource::<IceWorld>(),
        );
        info!(
            "ICE_REVIEW_STATUS frame={frame} active={} material={} contacts={} m3_delta={:.9} income_delta={:.9} aim={aim:?} meters={:?}",
            player.using_tool,
            p.material.key(),
            r.contacts,
            v.removed_m3() - r.before_m3,
            world.resource::<Ledger>().earned - r.before_earned,
            world.resource::<AudioMeters>()
        );
    }
}
pub(crate) fn frame(world: &mut World, frame: u32, case: &str) {
    if case == "ice-sound:forest" { forest::frame(world, frame); return; }
    if case.starts_with("ice-sound:mix-") {
        pair::frame(world, frame);
        return;
    }
    let Some(material) = requested(case) else {
        return;
    };
    if frame < 20
        || *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || !crate::session::volume_requested()
    {
        return;
    }
    world.resource_scope(|world,mut r:Mut<Review>|{
        if r.failed {return;}
        let result=(||->Result<(),String>{
            let now=world.resource::<Time<Real>>().elapsed_secs_f64();
            if !r.started {
                r.started=true;
                let seed=42;
                if world.resource::<RoundInfo>().seed!=seed {crate::session::begin_new_solo(world,seed)?;}
                info!("ICE_REVIEW_START seed={seed} material={} actual_thermal_and_output=true",material.key());
                return Ok(());
            }
            if frame<40 {return Ok(());}
            if r.plan.is_none(){
                let p=choose(world,material).ok_or("no actual uniform generated material column")?;
                prepare(world,&p)?;
                place(world,&p)?;
                r.plan=Some(p);
                r.ready_at=now; r.ready_frame=frame;
                return Ok(());
            }
            let p=r.plan.clone().unwrap();
            let key=tool(material);
            if frame<r.ready_frame+30 || now-r.ready_at<0.9 || !capture_ready() {return Ok(());}
            if !r.sent_buy{
                r.sent_buy=true;
                let at=world.resource::<Players>().get(world.resource::<LocalPlayer>().0).ok_or("player missing")?.pose.pos;
                if key=="atem" {world.resource_mut::<Outbox>().push(ActionKind::SelectTool(key.into()));}
                else{
                    let price=world.resource::<Balancing>().werkzeuge[key].preis;
                    if world.resource::<Ledger>().money<price{return Err(format!("real prep income below tool price {price}"));}
                    world.resource_mut::<Outbox>().push(ActionKind::Buy{item:ItemKey{category:Category::Werkzeug,key:key.into()},at});
                }
                info!("ICE_REVIEW_BUY_OR_SELECT key={key} real_outbox=true");
                return Ok(());
            }
            let id=world.resource::<LocalPlayer>().0;
            if world.resource::<Players>().get(id).is_none_or(|p|p.tool!=key) {return Ok(());}
            if r.started_at.is_none(){
                // Retain actual prep income only as a separate baseline.
                r.before_m3=world.resource::<IceWorld>().volume().unwrap().removed_m3();
                r.before_earned=world.resource::<Ledger>().earned;
                r.started_at=Some(now);
                info!("ICE_REVIEW_ACTUAL_BEGIN frame={frame} time_s={now:.6} tool={key} material={}",material.key());
            }
            let elapsed=now-r.started_at.unwrap();
            if elapsed<4.2 {actual_action(world,&p,true)?;}
            else if !r.released {
                actual_action(world,&p,false)?;
                r.released=true;
                info!("ICE_REVIEW_ACTUAL_END frame={frame} time_s={now:.6}");
            }
            observe(world,&mut r,&p,frame);
            if r.released && elapsed>5.0 && !r.final_log {
                r.final_log=true;
                let v=world.resource::<IceWorld>().volume().unwrap();
                let names=r.voices.iter().cloned().collect::<Vec<_>>();
                let break_sink=names.iter().any(|n|n.contains(&format!("break_{}_",material.key())));
                let contact_sink=names.iter().any(|n|n.contains(&format!("contact_{}.",material.key())));
                info!("ICE_REVIEW_RESULT material={} contacts={} break_sink={} contact_sink={} m3_delta={:.9} income_delta={:.9} sinks={names:?}",
                    material.key(),r.contacts,break_sink,contact_sink,v.removed_m3()-r.before_m3,world.resource::<Ledger>().earned-r.before_earned);
            }
            Ok(())
        })();
        if let Err(e)=result {r.failed=true;warn!("ICE_REVIEW_FAILED {e}");}
    });
}
