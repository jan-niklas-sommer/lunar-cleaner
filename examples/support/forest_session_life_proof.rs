//! E339 development route FOREST_LIFE_PROOF=<folder>. Opens a fresh solo world
//! through the same fieldbook intent as the menu, waits until residents have
//! arrived by the ordinary rules, then photographs every kind of scene.
//! FOREST_LIFE_PROOF_WARM=1 treats every place as thawed and hides the snow
//! layer. Those pictures show models, poses and staging, NOT a real thaw.
use super::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess};

#[derive(Resource)]
pub(super) struct LifeProof {
    out: PathBuf,
    warm: bool,
    frame: u32,
    asked: bool,
    settled: f64,
    shots: Vec<LifeId>,
    at: usize,
    into: u32,
    clock: std::time::Instant,
    /// 0 village, 1 cost, 2 walk to the lake, 3 lake.
    stage: u8,
    present: BTreeSet<LifeId>,
    done: BTreeSet<String>,
    aim: Option<DVec3>,
    walk: (DVec3, f64, f64),
    /// Real thaw: 0 walk, 1 melt, 2 stare, 3 look away, 4 picture.
    thaw: u8,
    detour: u32,
    /// Scenes are photographed; before that comes the real thaw.
    tour: bool,
    strict_done: bool,
    queue: Vec<(LifeId, DVec3, Vec<DVec3>)>,
    reach: f64,
    dog: Option<(LifeId, DVec3, Vec<DVec3>)>,
    todo: Option<DVec3>,
    /// Milliseconds with life drawn and without.
    cost: [Vec<f32>; 2],
}
const SHOT: u32 = 84;
const COST: u32 = 360;
/// Large flamethrower, free in the game's own sandbox.
const TOOL: usize = 8;

pub(super) fn install(app: &mut App) {
    let Some(out) = std::env::var_os("FOREST_LIFE_PROOF").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&out).expect("life proof folder");
    let warm = std::env::var("FOREST_LIFE_PROOF_WARM").as_deref() == Ok("1");
    println!("E339_PROOF assumed_thaw={warm}");
    app.insert_resource(LifeProof {
        out, warm, frame: 0, asked: false, settled: 0., shots: Vec::new(), at: 0, into: 0,
        clock: std::time::Instant::now(), stage: 0, present: default(), done: default(), aim: None, walk: (DVec3::ZERO, 0., 0.), thaw: 0, detour: 0, tour: warm, strict_done: false, queue: Vec::new(), reach: 0.5, dog: None, todo: None, cost: default(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1. / 30.)))
    .add_systems(Startup, |mut w: Single<&mut Window, With<PrimaryWindow>>| {
        w.visible = false;
        w.resolution = bevy::window::WindowResolution::new(1280, 720).with_scale_factor_override(1.);
        w.present_mode = bevy::window::PresentMode::AutoNoVsync;
    })
    .add_systems(Update, (open, steer.after(crate::native_session_input).before(crate::native_session_dispatch)))
    .add_systems(PostUpdate, (tidy, film).chain().after(super::tick).before(bevy::transform::TransformSystems::Propagate)
        .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
}
pub(super) fn warm(world: &World) -> bool {
    world.get_resource::<LifeProof>().is_some_and(|p| p.warm)
}
fn split() -> bool {
    std::env::var("FOREST_FIELDBOOK_LOCAL_SPLIT").as_deref() == Ok("1")
}
fn open(world: &mut World) {
    let ready = !world.contains_resource::<NativeSessionPlay>()
        && world.get_resource::<FieldState>().is_some_and(|s| !s.is_hidden())
        && world.get_resource::<ForestBookAccess>().is_some_and(|a| !a.busy && if split() { a.fresh_host.ready() } else { a.fresh_solo.ready() });
    let mut proof = world.resource_mut::<LifeProof>();
    proof.frame += 1;
    if ready && proof.frame > 60 && !proof.asked {
        proof.asked = true;
        println!("E339_PROOF start solo frame={}", proof.frame);
        world.write_message(if split() { FieldIntent::Host { port: 0 } } else { FieldIntent::StartSolo });
    }
    let proof = world.resource::<LifeProof>();
    if proof.frame > 12000 {
        println!("E339_PROOF timeout");
        world.write_message(AppExit::error());
    }
}
/// Ordinary local input only: looks around so that hidden moments happen, and
/// walks to the lake on foot.
fn steer(world: &mut World) {
    let pilot = world.resource::<Pilot>();
    let (dir, ahead, pitch) = (pilot.dir, pilot.heading, pilot.pitch);
    let mut proof = world.resource_mut::<LifeProof>();
    let dt = 1. / 30.;
    let mut movement = crate::MovementInput::default();
    let mut heat = false;
    if !proof.tour {
        let Some((_, at, _)) = proof.dog.clone() else { return };
        let turn = |to: DVec3| ahead.cross(to).dot(-dir).atan2(ahead.dot(to));
        match proof.thaw {
            0 => {
                movement.yaw_rad = turn(tangent(at, dir)).clamp(-2. * dt, 2. * dt);
                movement.forward = 1.;
                proof.walk.1 -= dt;
                proof.walk.2 -= dt;
                if proof.walk.1 <= 0. {
                    if (proof.walk.0 - dir).length() * at.length() < 0.4 && proof.walk.2 <= 0. { proof.detour += 1; proof.walk.2 = 1.2 + 1.2 * f64::from(proof.detour); }
                    proof.walk = (dir, 1., proof.walk.2);
                }
                if proof.walk.2 > 0. {
                    // Longer to the left, then longer to the right.
                    movement.right = if proof.detour % 2 == 0 { -1. } else { 1. };
                    movement.forward = if proof.walk.2 > 0.9 * f64::from(proof.detour) { -1. } else { 0. };
                }
            }
            1 | 2 => {
                let aim = if proof.thaw == 1 { proof.todo.unwrap_or(at) } else { at };
                let eye = dir * (at.length() + 1.65);
                let to = aim - eye;
                let off = turn(tangent(aim, dir));
                let down = to.normalize().dot(dir).asin() - pitch;
                movement.yaw_rad = off.clamp(-2. * dt, 2. * dt);
                movement.pitch_rad = down.clamp(-1.5 * dt, 1.5 * dt);
                let reach = tangent(aim, dir).length().min(1.) * (aim - dir * aim.length()).length();
                movement.forward = if proof.thaw == 1 && reach > proof.reach * 0.75 && off.abs() < 0.3 { 0.6 } else { 0. };
                // Slowly around the place: no point stays behind an obstacle.
                if proof.thaw == 1 && proof.into % 240 > 160 { movement.right = if proof.into % 960 < 480 { 0.7 } else { -0.7 }; }
                heat = proof.thaw == 1 && off.abs() < 0.08 && down.abs() < 0.08;
            }
            3 => {
                let away = -tangent(at, dir);
                movement.yaw_rad = turn(away).clamp(-2.5 * dt, 2.5 * dt);
            }
            _ => {}
        }
    } else
    if let (2, Some(aim)) = (proof.stage, proof.aim) {
        let to = tangent(aim, dir);
        movement.yaw_rad = ahead.cross(to).dot(-dir).atan2(ahead.dot(to)).clamp(-2. * dt, 2. * dt);
        movement.forward = 1.;
        movement.sprint = true;
        proof.walk.1 -= dt;
        proof.walk.2 -= dt;
        if proof.walk.1 <= 0. {
            if proof.walk.0.distance(dir) * 1000. < 0.4 && proof.walk.2 <= 0. { proof.detour += 1; proof.walk.2 = 1.2 + 1.2 * f64::from(proof.detour); }
            proof.walk = (dir, 1., proof.walk.2);
        }
        if proof.walk.2 > 0. {
                    // Longer to the left, then longer to the right.
                    movement.right = if proof.detour % 2 == 0 { -1. } else { 1. };
                    movement.forward = 0.;
                }
    } else if proof.shots.is_empty() && proof.stage != 1 {
        // A third of a turn, then a calm look.
        movement.yaw_rad = if proof.frame % 90 < 40 { 3. * dt * 0.6 } else { 0. };
    }
    let tool = world.get_resource::<NativeSessionPlay>().and_then(|p| p.bridge.economy().map(|e| (e.sandbox(), e.selected_index(), f64::from(e.selected().reach_m))));
    let mut proof = world.resource_mut::<LifeProof>();
    if let Some((_, _, reach)) = tool { proof.reach = reach; }
    let buy = tool.is_some_and(|t| t.0 && t.1 != TOOL) && proof.frame % 30 == 0;
    if let Some(mut play) = world.get_resource_mut::<NativeSessionPlay>()
        && let Some((frame, _)) = play.queued.as_mut() && !frame.simulation_paused
    {
        if buy {
            frame.local = crate::RuntimeInput { controls_enabled: false, shop_open: true, shop_allowed: true, shop: Some(crate::ShopAction::PurchaseAndSelect(TOOL)), ..default() };
            return;
        }
        frame.local = crate::RuntimeInput { movement, controls_enabled: true, heat_held: heat, ..default() };
    }
}
fn tidy(world: &mut World) {
    if world.get_resource::<FieldState>().is_none_or(|s| !s.is_hidden()) {
        return;
    }
    let mut ui = world.query_filtered::<&mut Visibility, (With<Node>, Without<ChildOf>)>();
    for mut v in ui.iter_mut(world) {
        v.set_if_neq(Visibility::Hidden);
    }
    if warm(world) {
        // Not through Visibility: the game checks that before it swaps chunks.
        let parts: Vec<Entity> = world.get_resource::<crate::GlobeSnow>().into_iter()
            .flat_map(|s| s.resident.values().filter_map(|r| r.part.as_ref().map(|p| p.0))).collect();
        for e in parts {
            if let Ok(mut e) = world.get_entity_mut(e) && !e.contains::<RenderLayers>() {
                e.insert(RenderLayers::none());
            }
        }
    }
}
fn film(world: &mut World) {
    if !world.contains_resource::<NativeSessionPlay>() || !world.contains_resource::<Pilot>() {
        return;
    }
    if world.resource::<NativeSessionPlay>().fatal_visual {
        println!("E339_PROOF fatal {}", world.resource::<NativeSessionPlay>().status);
        world.write_message(AppExit::error());
        return;
    }
    world.resource_scope(|world, mut proof: Mut<LifeProof>| {
        world.resource_scope(|world, mut life: Mut<NativeLife>| {
            let ms = proof.clock.elapsed().as_secs_f32() * 1000.;
            proof.clock = std::time::Instant::now();
            if proof.frame % 150 == 0 {
                let of = |f: fn(&Phase) -> bool| life.places.keys().filter(|id| f(&life.cycle.phase(**id))).count();
                println!("E339_PROOF frame={} places={} thawed={} loading={} ready={} present={} ms={ms:.1}", proof.frame, life.places.len(),
                    life.thawed.values().filter(|t| **t).count(), of(|p| matches!(p, Phase::Queued)), of(|p| matches!(p, Phase::Ready { .. })),
                    life.scenes.values().filter(|s| s.shown).count());
                let out: Vec<String> = life.places.values().filter(|p| life.scenes.get(&p.id).is_none_or(|s| !s.shown))
                    .map(|p| format!("{:?}:{:?}", p.role, life.cycle.phase(p.id))).collect();
                println!("E339_PROOF stage={} away={}", proof.stage, out.join(" "));
            }
            if !proof.tour {
                return real(world, &mut proof, &mut life);
            }
            if proof.stage == 2 {
                let here = world.resource::<Pilot>().dir;
                proof.into += 1;
                if proof.aim.is_none_or(|a| (a - here * a.length()).length() < 16.) || proof.into > 2400 {
                    println!("E339_PROOF lake reached after {} frames", proof.into);
                    (proof.stage, proof.into, proof.settled) = (3, 0, 0.);
                }
                return;
            }
            if proof.stage == 1 {
                if cost(world, &mut proof, &mut life, ms) {
                    proof.into = 0;
                    proof.aim = life.villages.values().flatten().filter(|p| p.role == Role::ShoreAngler).map(|p| p.frame.origin)
                        .min_by(|a, b| { let h = world.resource::<Pilot>().dir; (a.normalize() - h).length().total_cmp(&(b.normalize() - h).length()) });
                    println!("E339_PROOF lake={:?}", proof.aim.map(|a| a.normalize().distance(world.resource::<Pilot>().dir) * a.length()));
                    proof.stage = 2;
                    if !proof.warm { proof.aim = None; }
                    if proof.aim.is_none() {
                        println!("E339_PROOF partial without lake (not full E339 acceptance)");
                        world.write_message(AppExit::error());
                    }
                }
                return;
            }
            if proof.shots.is_empty() {
                let waiting = life.scenes.values().any(|s| !s.shown && s.loaded());
                proof.settled = if life.scenes.values().any(|s| s.shown) && !waiting { proof.settled + 1. } else { proof.settled + 0.15 };
                if proof.settled < 120. {
                    return;
                }
                let mut seen = std::mem::take(&mut proof.done);
                for (id, s) in life.scenes.iter().filter(|(_, s)| s.shown) {
                    let kind = format!("{:?}", s.place.role);
                    if seen.insert(kind.split([' ', '{']).next().unwrap().to_owned() + if s.place.role.is_wild() { &kind } else { "" }) {
                        proof.shots.push(*id);
                    }
                }
                proof.done = seen;
                println!("E339_PROOF shots={} of {} places", proof.shots.len(), life.places.len());
                if proof.shots.is_empty() {
                    world.write_message(AppExit::error());
                }
                return;
            }
            let (at, into) = (proof.at, proof.into);
            proof.into += 1;
            let Some(id) = proof.shots.get(at).copied() else {
                (proof.at, proof.into, proof.shots) = (0, 0, Vec::new());
                proof.stage += 1;
                if proof.stage > 3 {
                    println!("E339_PROOF done");
                    world.write_message(AppExit::Success);
                }
                return;
            };
            if let Some(s) = life.scenes.get(&id) {
                let f = s.animal.as_ref().and_then(|(a, _)| Frame::looking(a.foot, a.foot, a.heading)).unwrap_or(s.parts.first().map_or(s.place.frame, |p| s.stand(p, s.clock + s.offset())));
                let (far, around, high, aim) = match s.place.role {
                    Role::Woodyard => (3.2, 1.0, 1.6, 0.75),
                    Role::Bench => (2.8, 0.45, 1.4, 0.75),
                    Role::Talk { .. } => (3.0, 0.5, 1.6, 0.95),
                    Role::Fire => (3.4, 0.6, 1.5, 0.35),
                    Role::Cook => (1.5, 1.9, 1.75, 1.15),
                    Role::RoofCat { .. } => (1.7, 0.8, 0.7, 0.12),
                    Role::Bird { .. } => (0.9, 0.9, 0.3, 0.07),
                    Role::Dog => (1.8, 0.7, 0.8, 0.2),
                    Role::ShoreAngler => (3.6, 2.2, 1.7, 0.9),
                    Role::BoatAngler => (4.6, 0.9, 1.7, 0.6),
                    Role::Wild(_) => (2.6, 0.9, 0.8, 0.35),
                };
                look(world, &f, far, around, high, aim);
                let long = matches!(s.place.role, Role::Woodyard | Role::ShoreAngler | Role::BoatAngler);
                if into >= 24 && into % 24 == 0 && into < if long { 24 * 12 } else { SHOT } {
                    let kind: String = format!("{:?}", s.place.role).chars().filter(char::is_ascii_alphanumeric).collect();
                    let path = proof.out.join(format!("{at:02}-{kind}-{:02}.png", into / 24));
                    world.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
                }
            }
            let long = life.scenes.get(&id).is_some_and(|s| matches!(s.place.role, Role::Woodyard | Role::ShoreAngler | Role::BoatAngler));
            if proof.into >= if long { 24 * 12 } else { SHOT } {
                proof.into = 0;
                proof.at += 1;
            }
        });
    });
}
/// The whole promise with a real thaw: melt one place with the ordinary tool,
/// keep looking (nobody may appear), look away, look back.
fn real(world: &mut World, proof: &mut LifeProof, life: &mut NativeLife) {
    let dir = world.resource::<Pilot>().dir;
    proof.into += 1;
    let Some((id, at, disc)) = proof.dog.clone() else {
        // Nothing before ground and snow are really on the screen.
        let ready = world.resource::<NativeSessionPlay>().snow_ready && world.resource::<WorldView>().center.is_some();
        proof.settled = if ready { proof.settled + 1. } else { 0. };
        if proof.settled < 150. {
            return;
        }
        let from = dir * life.places.values().next().map_or(1., |p| p.frame.origin.length());
        let homes: Vec<DVec3> = world.resource::<GlobalDecorBridge>().support().buildings().map(|b| b.frame.origin)
            .filter(|b| b.distance(from) < 80.).collect();
        let clear = |to: DVec3| homes.iter().map(|h| {
            let k = ((*h - from).dot(to - from) / (to - from).length_squared()).clamp(0., 1.);
            h.distance(from + (to - from) * k)
        }).fold(f64::INFINITY, f64::min);
        // Small places first: the snow mesh of the base game stops the session
        // when too many triangles of one chunk are half melted.
        // FOREST_LIFE_PROOF_HOME=1 replays the reported abort: home chunk first.
        let stream = world.resource::<crate::GlobalStreamRender>();
        let chunk = |to: DVec3| stream.state().grid().cell_for(to.normalize());
        let replay = std::env::var("FOREST_LIFE_PROOF_HOME").as_deref() == Ok("1");
        let home = chunk(dir);
        let rank = |p: &Place| ((chunk(p.frame.origin) == home) != replay, if p.role == Role::Dog { 0 } else if p.role.is_wild() { 1 } else { 2 }, (p.frame.origin.distance(from) / 8.) as i32);
        let mut order: Vec<&Place> = life.places.values().filter(|p| matches!(p.role, Role::Dog | Role::Wild(_) | Role::Fire)).collect();
        order.sort_by_key(|p| std::cmp::Reverse(rank(p)));
        for p in &order {
            println!("E330_REAL candidate {:?} chunk={:?} clear={:.1} away={:.1}", p.role, chunk(p.frame.origin), clear(p.frame.origin), p.frame.origin.distance(from));
        }
        proof.queue = order.iter().map(|p| (p.id, p.frame.origin, p.thaw.clone())).collect();
        proof.dog = proof.queue.pop();
        proof.walk = (DVec3::ZERO, 1., 0.);
        proof.into = 0;
        return;
    };
    let shown = life.scenes.get(&id).is_some_and(|s| s.shown);
    let far = (dir * at.length()).distance(at);
    let out = proof.out.clone();
    let shot = |world: &mut World, name: &str| {
        world.spawn(Screenshot::primary_window()).observe(save_to_disk(out.join(name)));
    };
    let left: Vec<DVec3> = world.get_resource::<NativeSessionPlay>().and_then(|p| p.bridge.surface())
        .map(|f| disc.iter().filter(|d| f.frost_at(**d) != Some(0)).copied().collect()).unwrap_or(disc);
    if proof.into % 90 == 0 {
        println!("E330_REAL step={} status={:?} far={far:.2} frozen_points={} thawed={:?} phase={:?} shown={shown}", proof.thaw, world.resource::<NativeSessionPlay>().status, left.len(),
            life.thawed.get(&id), life.cycle.phase(id));
    }
    let next = match proof.thaw {
        0 => {
            if proof.into == 30 { shot(world, "1-gefroren.png"); }
            if proof.into % 600 == 599 { shot(world, &format!("0-unterwegs-{}.png", proof.into)); }
            far < (proof.reach * 0.5).max(2.6)
        }
        1 => {
            // Give up on a place that cannot be reached.
            if proof.into > 1200 {
                println!("E330_REAL place not completely reachable, {} points left", left.len());
                shot(world, &format!("1b-nicht-fertig-{}.png", proof.frame));
                if proof.strict_done { return next_place(world, proof); }
                (proof.dog, proof.into, proof.detour, proof.thaw) = (proof.queue.pop(), 0, 0, 0);
                if proof.dog.is_none() {
                    println!("E330_REAL FAIL no reachable target completely thawed");
                    world.write_message(AppExit::error());
                }
                return;
            }
            proof.todo = left.get(proof.into as usize / 40 % left.len().max(1)).map(|d| *d * at.length());
            life.thawed.get(&id) == Some(&true)
        }
        2 => {
            if shown {
                println!("E330_REAL FAIL did not establish a watched-empty thawed place");
                shot(world, "2-fail-nicht-leer.png");
                world.write_message(AppExit::error());
                return;
            }
            if proof.into == 200 {
                shot(world, "2-aufgetaut-hingesehen-leer.png");
                println!("E330_REAL watched for 200 frames, phase={:?} shown={shown}", life.cycle.phase(id));
            }
            proof.into > 230
        }
        3 => {
            if shown && proof.todo.is_some() {
                proof.todo = None;
                let to = tangent(at, dir);
                println!("E330_REAL appeared, angle to view={:.0} deg after {} frames", world.resource::<Pilot>().heading.angle_between(to).to_degrees(), proof.into);
            }
            shown && proof.into > 90
        }
        _ => {
            if let Some(s) = life.scenes.get(&id) {
                look(world, &s.place.frame, if s.place.role == Role::Dog { 2.2 } else { 4. }, 0.7, 1.5, 0.4);
            }
            if proof.into == 40 { shot(world, "3-nach-echtem-auftauen.png"); }
            if proof.into > 80 {
                println!("E330_REAL strict check done");
                proof.queue = life.places.values().filter(|p| p.id != id && matches!(p.role, Role::Dog | Role::Fire | Role::Woodyard | Role::Talk { .. } | Role::Bench))
                    .map(|p| (p.id, p.frame.origin, p.thaw.clone())).collect();
                next_place(world, proof);
            }
            return;
        }
    };
    if next && proof.thaw == 1 && proof.strict_done {
        println!("E330_REAL further place thawed");
        return next_place(world, proof);
    }
    if proof.thaw == 0 && proof.into > 900 && proof.strict_done {
        return next_place(world, proof);
    }
    if proof.thaw == 0 && proof.into > 1500 {
        println!("E330_REAL place not reached, trying the next one");
        (proof.dog, proof.into, proof.detour) = (proof.queue.pop(), 0, 0);
        if proof.dog.is_none() {
            println!("E330_REAL FAIL no target reachable");
            world.write_message(AppExit::error());
        }
        return;
    }
    if next {
        proof.thaw += 1;
        proof.into = 0;
        proof.todo = Some(at);
        println!("E330_REAL step {} frame={}", proof.thaw, proof.frame);
    }
}
fn next_place(world: &World, proof: &mut LifeProof) {
    proof.strict_done = true;
    let here = world.resource::<Pilot>().dir;
    proof.queue.sort_by(|a, b| (b.1.normalize() - here).length().total_cmp(&(a.1.normalize() - here).length()));
    (proof.thaw, proof.into, proof.detour, proof.settled) = (0, 0, 0, 0.);
    proof.walk = (DVec3::ZERO, 1., 0.);
    proof.dog = proof.queue.pop();
    if proof.dog.is_none() {
        println!("E330_REAL all places visited, frame={}", proof.frame);
        proof.tour = true;
    }
}
/// Same view of the square, life drawn and not drawn. True when finished.
fn cost(world: &mut World, proof: &mut LifeProof, life: &mut NativeLife, ms: f32) -> bool {
    let into = proof.into;
    if into == 0 {
        proof.present = life.scenes.iter().filter(|(_, s)| s.shown).map(|(id, _)| *id).collect();
    }
    proof.into += 1;
    let hide = into / 60 % 2 == 1;
    if into % 60 > 15 {
        proof.cost[usize::from(hide)].push(ms);
    }
    let over = into >= COST;
    for (id, s) in life.scenes.iter_mut().filter(|(id, _)| proof.present.contains(id)) {
        s.shown = over || !hide;
        let _ = id;
    }
    if let Some(s) = life.scenes.values().find(|s| s.place.role == Role::Fire).or(life.scenes.values().find(|s| s.shown)) {
        look(world, &s.place.frame, 11., 0.5, 3.2, 1.);
    }
    if into == 40 {
        world.spawn(Screenshot::primary_window()).observe(save_to_disk(proof.out.join("90-Dorfplatz.png")));
    }
    if over {
        let mid = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); (v[v.len() / 2], v[v.len() * 95 / 100]) };
        let [mut a, mut b] = std::mem::take(&mut proof.cost);
        println!("E339_PROOF actors={} frame_ms with_life median/p95={:.2?} without={:.2?}", proof.present.len(), mid(&mut a), mid(&mut b));
    }
    over
}
/// Camera on a circle around a frame, angle measured from its front.
fn look(world: &mut World, f: &Frame, far: f64, around: f64, high: f64, aim: f64) {
    let chart = world.resource::<Pilot>().frame;
    let eye = f.point(DVec3::new(around.sin() * far, high, -around.cos() * far));
    let p = |b: DVec3| chart.body_to_local(b).as_vec3();
    let pose = Transform::from_translation(p(eye)).looking_at(p(f.point(DVec3::Y * aim)), chart.vector_to_local(f.up).as_vec3());
    let mut q = world.query_filtered::<&mut Transform, With<GlobalCamera>>();
    if let Ok(mut t) = q.single_mut(world) {
        *t = pose;
    }
}
