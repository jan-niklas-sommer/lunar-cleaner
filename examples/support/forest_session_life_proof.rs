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
    watched_frames: u32,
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
        clock: std::time::Instant::now(), stage: 0, present: default(), done: default(), aim: None, walk: (DVec3::ZERO, 0., 0.), thaw: 0, detour: 0, tour: warm, strict_done: false, watched_frames: 0, queue: Vec::new(), reach: 0.5, dog: None, todo: None, cost: default(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1. / 30.)))
    .add_systems(Startup, |mut w: Single<&mut Window, With<PrimaryWindow>>| {
        // E341 requires a real visible swapchain frame before the fieldbook may
        // consume StartSolo. A hidden screenshot window can never prove entry.
        w.visible = true;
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
        if !proof.warm && ambient_life::models::ENTWURF {
            println!("E339_PROOF FAIL draft asset table forbids a real acceptance probe");
            world.write_message(AppExit::error());
            return;
        }
        println!("E339_PROOF start frame={} split={} compact_requested={} draft_model_table={}",
            proof.frame, split(), std::env::var("FOREST_FIELDBOOK_COMPACT_SOLO").as_deref() == Ok("1"), ambient_life::models::ENTWURF);
        world.write_message(if split() { FieldIntent::Host { port: 0 } } else { FieldIntent::StartSolo });
    }
    let proof = world.resource::<LifeProof>();
    if proof.frame > 12000 {
        println!("E339_PROOF timeout");
        world.write_message(AppExit::error());
    }
}
/// Observe the actual primary world camera in its current chart. Never
/// reconstruct a fake eye from the target's radius: slopes, crouch and the
/// selected world's scale all matter.
fn actual_view(world: &mut World) -> Option<(LocalFrame, View)> {
    let chart = world.get_resource::<Pilot>()?.frame;
    let mut cameras = world.query_filtered::<(&Camera, &Projection, &Transform, Option<&RenderLayers>, Has<ChildOf>), With<GlobalCamera>>();
    let (camera, projection, at, layers, child) = cameras.single(world).ok()?;
    if child || !camera.is_active || layers.is_some_and(|l| !l.intersects(&RenderLayers::layer(0))) {
        return None;
    }
    let Projection::Perspective(lens) = projection else { return None };
    let aspect = camera.viewport.as_ref().map_or(f64::from(lens.aspect_ratio), |v| {
        f64::from(lens.aspect_ratio).max(f64::from(v.physical_size.x) / f64::from(v.physical_size.y.max(1)))
    });
    let eye = chart.local_to_body(at.translation.as_dvec3());
    let forward = chart.local_to_body((at.translation + *at.forward()).as_dvec3()) - eye;
    Some((chart, View::picture(eye, forward, f64::from(lens.fov), aspect, 0.)?))
}

/// A direct look in this exact frame: center is inside the actual view and
/// unobstructed by the actual scene contacts or terrain. Unsupported/missing
/// contact data is not evidence that the site was watched.
fn direct_witness(
    world: &mut World,
    contacts: &mut bevy::ecs::system::SystemState<crate::SceneContactQuery>,
    at: DVec3,
) -> bool {
    let Some((chart, v)) = actual_view(world) else { return false };
    let target = at + at.normalize() * 0.45;
    let line = target - v.eye;
    let distance = line.length();
    if distance <= 0.15 || v.forward.angle_between(line) > 12_f64.to_radians()
        || terrain_blocks(&world.resource::<WorldView>().terrain, v.eye, target)
    {
        return false;
    }
    let Some(ray) = crate::AimRay::new(chart.body_to_local(v.eye).as_vec3(), chart.vector_to_local(line).as_vec3(), (distance - 0.05) as f32) else { return false };
    contacts.get(world).ok().and_then(|scene| scene.collect(ray).ok()).is_some_and(|hits| hits.is_empty())
}

/// Ordinary local input only: looks around so that hidden moments happen, and
/// walks to the lake on foot.
fn steer(world: &mut World) {
    if !world.contains_resource::<NativeSessionPlay>() || !proof_may_present(world) {
        return;
    }
    let pilot = world.resource::<Pilot>();
    let (dir, ahead, pitch) = (pilot.dir, pilot.heading, pilot.pitch);
    let camera = actual_view(world);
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
                let Some((_, camera)) = camera else { return };
                let aim = if proof.thaw == 1 { proof.todo.unwrap_or(at) } else { at + at.normalize() * 0.45 };
                let to = aim - camera.eye;
                let Some(direction) = to.try_normalize() else { return };
                let flat = to - dir * to.dot(dir);
                let off = if flat.length() > 0.1 { turn(flat.normalize()) } else { 0. };
                let down = direction.dot(dir).clamp(-1., 1.).asin() - pitch;
                movement.yaw_rad = off.clamp(-2. * dt, 2. * dt);
                movement.pitch_rad = down.clamp(-1.5 * dt, 1.5 * dt);
                let reach = flat.length();
                movement.forward = if proof.thaw == 1 && reach > proof.reach * 0.75 && off.abs() < 0.3 { 0.6 } else { 0. };
                // The real starting breath can reach ground from a crouched
                // stance; the actual move is still processed by normal input.
                movement.crouch = proof.thaw == 1 && proof.reach < 2.;
                // Slowly around the place: no point stays behind an obstacle.
                if proof.thaw == 1 && proof.into % 240 > 160 { movement.right = if proof.into % 960 < 480 { 0.7 } else { -0.7 }; }
                // Only an ordinary tool action with a confirmed aiming target
                // and an actual nearly-aligned camera is offered.
                heat = proof.thaw == 1 && proof.todo.is_some()
                    && camera.forward.angle_between(direction) < 0.08
                    && off.abs() < 0.08 && down.abs() < 0.08;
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
/// Entry, fade and failure UI belong to E341, not to the evidence camera.
fn proof_may_present(world: &World) -> bool {
    world.get_resource::<FieldState>().is_some_and(FieldState::is_hidden)
        && !crate::native_loading::input_blocked(world)
}
fn tidy(world: &mut World) {
    if !proof_may_present(world) {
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
fn film(
    world: &mut World,
    contacts: &mut bevy::ecs::system::SystemState<crate::SceneContactQuery>,
) {
    if !world.contains_resource::<NativeSessionPlay>() || !world.contains_resource::<Pilot>() {
        return;
    }
    let play = world.resource::<NativeSessionPlay>();
    if play.fatal_visual || play.status.starts_with("Schneedarstellung bleibt unvollstaendig") {
        println!("E339_PROOF FAIL actual snow visual gate: {}", play.status);
        world.write_message(AppExit::error());
        return;
    }
    if !proof_may_present(world) {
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
                return real(world, &mut proof, &mut life, contacts);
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
fn real(
    world: &mut World,
    proof: &mut LifeProof,
    life: &mut NativeLife,
    contacts: &mut bevy::ecs::system::SystemState<crate::SceneContactQuery>,
) {
    let dir = world.resource::<Pilot>().dir;
    proof.into += 1;
    let Some((id, at, disc)) = proof.dog.clone() else {
        // Nothing before ground and snow are really on the screen.
        let ready = world.resource::<NativeSessionPlay>().snow_ready && world.resource::<WorldView>().center.is_some();
        proof.settled = if ready { proof.settled + 1. } else { 0. };
        if proof.settled < 150. {
            return;
        }
        let identity = world.resource::<NativeSessionPlay>().bridge.profile().identity();
        println!("E339_PROOF actual world={identity:?} radius_m={:.2}", world.resource::<WorldView>().terrain.radius_m());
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
    let canon_thawed = life.places.get(&id).is_some_and(|p| {
        place_thawed(world.resource::<NativeSessionPlay>(), world.resource::<GlobalDecorBridge>(), p)
    });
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
            // Aim at the real sampled ice/water or earth surface, not a
            // different-radius approximation of the center of the habitat.
            proof.todo = left.get(proof.into as usize / 40 % left.len().max(1)).and_then(|d| {
                world.resource::<WorldView>().terrain.sample(*d).map(|s| s.direction * s.water_surface_radius_m.unwrap_or(s.ground_radius_m))
            });
            canon_thawed
        }
        2 => {
            if shown {
                println!("E330_REAL FAIL did not establish a watched-empty thawed place (verified direct frames={})", proof.watched_frames);
                shot(world, "2-fail-nicht-leer.png");
                world.write_message(AppExit::error());
                return;
            }
            if !canon_thawed || !direct_witness(world, contacts, at) {
                proof.watched_frames = 0;
            } else {
                proof.watched_frames += 1;
            }
            if proof.watched_frames == 200 {
                shot(world, "2-aufgetaut-hingesehen-leer.png");
                println!("E330_REAL direct view verified for 200 consecutive frames, phase={:?} shown={shown}", life.cycle.phase(id));
            }
            if proof.into > 900 {
                println!("E330_REAL FAIL could not establish uninterrupted direct watched-empty proof");
                world.write_message(AppExit::error());
                return;
            }
            proof.watched_frames > 230
        }
        3 => {
            if shown && proof.todo.is_some() {
                let Some((_, camera)) = actual_view(world) else {
                    println!("E330_REAL FAIL primary camera unknown at admission");
                    world.write_message(AppExit::error());
                    return;
                };
                let offscreen = life.scenes.get(&id).is_some_and(|s| {
                    let mut hulls = s.hulls(life.clock);
                    if let Ok(settings) = &life.settings {
                        s.effect_hulls(settings, &mut hulls);
                    }
                    !hulls.is_empty() && hulls.iter().all(|h| sight::outside_picture(&camera, h))
                });
                if !offscreen {
                    // This proof explicitly promises offscreen return. A
                    // genuine occlusion may be valid during play, but is not
                    // a witnessed offscreen admission in this native route.
                    println!("E330_REAL FAIL offscreen return not witnessed");
                    world.write_message(AppExit::error());
                    return;
                }
                proof.todo = None;
                println!("E330_REAL appeared fully outside actual camera after {} frames; angle={:.0} deg", proof.into, camera.forward.angle_between(at - camera.eye).to_degrees());
            }
            shown && proof.todo.is_none() && proof.into > 90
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
        proof.watched_frames = 0;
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

#[cfg(test)]
mod presentation_gate_tests {
    use super::*;
    use cozy_menu::loading::{LoadingPlugin, LoadingScreen, Problem, Route};

    #[test]
    fn proof_preserves_root_during_entry_and_failure_then_can_hide_it_after_dismissal() {
        let mut app = App::new();
        // Registration only: no renderer hardware, frame, asset or fake receipt.
        app.insert_sub_app(bevy::render::RenderApp, bevy::app::SubApp::new());
        app.add_plugins(LoadingPlugin);
        let world = app.world_mut();
        let mut book = FieldState::default();
        book.hide_for_gameplay();
        world.insert_resource(book);
        let root = world.spawn((Node::default(), Visibility::Inherited)).id();
        let epoch = world.resource_mut::<LoadingScreen>().begin(Route::New).unwrap();
        tidy(world);
        assert_eq!(world.get::<Visibility>(root), Some(&Visibility::Inherited));
        world.resource_mut::<LoadingScreen>().fail(epoch, Problem::Source);
        tidy(world);
        assert_eq!(world.get::<Visibility>(root), Some(&Visibility::Inherited));
        world.resource_mut::<LoadingScreen>().dismiss(epoch);
        tidy(world);
        assert_eq!(world.get::<Visibility>(root), Some(&Visibility::Hidden));
    }
}
