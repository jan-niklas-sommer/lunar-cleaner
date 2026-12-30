//! Opt-in V12 new game. No camera, no replay, no slot import. Each player
//! earns with their breath. Only the Host has the direct V12 shop and wallet.
use super::*;
mod catalog;

const TOOL: &str = "feuerstock";
const CUES: [&str; 15] = [
    "preroll", "earn1", "earn2", "earn3", "earn4", "earn5", "earn6", "settle",
    "workbench", "strike", "meet", "pull_back", "doorway", "sidestep", "window",
];
const SECONDS: [f64; 15] = [
    2.4, 5.2, 5.2, 5.2, 5.2, 5.2, 5.2, 1.9, 0.7, 3.8, 3.7, 3.8, 2.4, 3.6, 2.2,
];

/// Observe the original mounted tool and the two glove slots of *its own* rig.
/// These are renderer prerequisites, never a statement about final pixels.
fn original_mount(world: &World) -> bool {
    let Some(tool) = global_tool_presentation::actual_mounted_root(world, TOOL) else { return false };
    let Some(parent) = world.get::<ChildOf>(tool) else { return false };
    let Some(parts) = world.get::<Children>(parent.parent()) else { return false };
    ["hand_l", "hand_r"].iter().all(|&id| {
        parts.iter().any(|e| {
            world.get::<Name>(e).is_some_and(|n| n.as_str() == id)
                && world.get::<Visibility>(e) == Some(&Visibility::Inherited)
                && world.get::<InheritedVisibility>(e).is_some_and(|v| v.get())
        })
    })
}

/// A second natural view of the same porch. If the lateral movement is not
/// walkable, keep the same standing marks and change only the viewing angle.
fn side_marks(view: &WorldView, plan: Blocking, radius: f64) -> [DVec3; 2] {
    let [a, b] = plan.paths;
    let across = tangent(b.step - a.step, plan.door);
    let away = tangent(a.step + b.step, plan.door);
    let p = (a.end * radius + across * 1.65 + away * 0.50).normalize();
    let q = (b.end * radius - across * 1.10 + away * 0.18).normalize();
    if open_segment(view, a.end, p) && open_segment(view, b.end, q) {
        [p, q]
    } else {
        [a.end, b.end]
    }
}

#[derive(Resource, Default)]
struct Take {
    slate: Option<Slate>,
    compact: CompactTake,
    binding: Option<(replica::WorldIdentity, u64)>,
    side: Option<DVec3>,
    order: Option<catalog::Order>,
    paid: bool,
    start_area: f64,
    second_area: f64,
    cue: usize,
    elapsed: f64,
    waiting: f64,
    mounted_s: f64,
    coverage: f64,
    done: bool,
}

impl Take {
    fn mark(&mut self, n: u32) -> Check<bool> {
        self.slate.as_mut().ok_or("no_slate")?.mark(n)
    }

    fn advance(&mut self, world: &mut World, clock: u64, host: bool) -> Check<()> {
        let role = if host { "host" } else { "guest" };
        let dt = world.resource::<Time>().delta_secs_f64();
        if dt <= 0. { return Ok(()); }
        if self.slate.is_none() {
            if ["APPROACH", "AT_CABIN", "CONTINUE", "CROUCH", "FOLLOW"].iter()
                .any(|k| super::super::parameter(k, "0") != "0")
                || std::env::var_os("FILM_RECIPE").is_some() {
                return Err("firesteel_requires_native_camera");
            }
            self.slate = Some(Slate::new(host)?);
        }
        self.waiting += dt;
        if self.waiting > 90. { return Err("no_rendezvous"); }
        if host && !world.query_filtered::<&Window, With<PrimaryWindow>>()
            .single(world).is_ok_and(|w| w.focused) {
            return Err("host_input_focus");
        }

        // read() intentionally refuses a menu frame. During an order only
        // service the original book, never issue a concurrent movement frame.
        if let Some(order) = self.order.as_mut() {
            let p = world.resource::<NativeSessionPlay>();
            let hud = p.controls.hud(&p.bridge).map_err(|_| "shop_hud")?;
            if !host || p.fatal_visual || p.bridge.fault().is_some() || p.controls.fault().is_some()
                || p.bridge.network_world().zip(hud.guest_session) != self.binding {
                return Err("shop_binding_changed");
            }
            if self.waiting > 25. { return Err("catalog_timeout"); }
            if order.tick(world, clock, dt)? {
                self.paid = true;
                self.order = None;
                self.elapsed = 0.;
            }
            return Ok(());
        }
        let Some(s) = read(world, host)? else { return Ok(()) };
        let bound = (s.id, s.hud.guest_session.ok_or("session")?);
        if !s.v12 || *self.binding.get_or_insert(bound) != bound { return Err("wrong_v12_binding"); }
        let gap = s.distance(s.there);
        if gap > 8.5 { return Err("out_of_formation"); }
        let area = s.hud.confirmed_area_m2.ok_or("missing_surface")?;
        if self.compact.opening.is_none() {
            if gap > 0.25 || !s.breath || area != 0. { return Err("not_fresh_v12"); }
            let view = world.resource::<WorldView>();
            let (mark, plan) = v12_marks(view, s, host).ok_or("no_cabin_route")?;
            self.compact.opening = Some((mark, plan));
            self.side = Some(side_marks(view, plan, s.radius)[if host { 0 } else { 1 }]);
            self.start_area = area;
            println!("DUO PROFILE role={role} clock={clock} profile=V12 wallet=host_only");
            println!("DUO PLAN role={role} clock={clock} model={} slot={} travel_s={:.3}",
                plan.model, plan.slot, plan.travel);
        }
        let (mark, plan) = self.compact.opening.ok_or("missing_plan")?;
        if !self.compact.moving {
            self.compact.moving = self.mark(9)?;
            if !self.compact.moving {
                queue(world, RuntimeInput { controls_enabled: true, ..default() });
                return Ok(());
            }
        }
        if self.cue == 0 && self.elapsed == 0. {
            let input = self.compact.sidestep(s, mark, dt)?;
            if self.compact.still_s < 0.70 || gap < 1.65 || !self.mark(10)? {
                queue(world, input);
                return Ok(());
            }
        }

        let i = self.cue;
        let t = self.elapsed;
        let left = SECONDS[i] - t;
        let path = plan.paths[if host { 0 } else { 1 }];
        let last = self.side.ok_or("missing_side")?;
        let goal = match i {
            1..=6 => Some(mark.lerp(path.bank, i as f64 / 6.).normalize()),
            9 => Some(path.trail),
            10 => Some(path.step),
            11 => Some(path.end),
            13 => Some(last),
            _ => None,
        };
        if i < 8 && !s.breath { return Err("unexpected_tool"); }
        if i == 8 && host && !self.paid {
            if !s.hud.shop_available || area <= self.start_area { return Err("workbench_unavailable"); }
            self.order = Some(catalog::Order::open(world, clock)?);
            return Ok(());
        }
        let mounted = host && self.paid && original_mount(world);
        if mounted {
            self.mounted_s += dt;
        } else {
            self.mounted_s = 0.;
            if self.paid && i == 8 && t > 10. { return Err("no_two_glove_mount"); }
        }
        let fraction = (t / SECONDS[i]).clamp(0., 1.);
        let smooth = fraction * fraction * (3. - 2. * fraction);
        let yaw: f64 = if !host { 0. } else { match i {
            11 => 0.315 * smooth,
            12 => 0.315,
            13 => 0.315 - 0.135 * smooth,
            14 => 0.18,
            _ => 0.,
        }};
        let direct = tangent(s.there, s.here);
        let partner = direct * yaw.cos() + direct.cross(s.here) * yaw.sin();
        let working = i <= 6 || (i == 9 && host && t < 3.1);
        let (look, pitch) = if working { (plan.door, -1.23) } else { (partner, s.partner_pitch() + 0.025) };
        let walk = goal.map(|q| (q, left - 0.65));
        let breathe = (1..=6).contains(&i) && left > 0.35;
        let mut input = controls(s, dt, host, look, pitch, walk, breathe);
        if i == 9 && host {
            input.heat_held = mounted && gap < 7.5 && s.pitch < -1.02 && (1.0..3.0).contains(&t);
        }
        self.compact.ease(&mut input, dt);
        queue(world, input);
        let framing = s.parka && s.score_ready() && direct.dot(s.heading) > 0.92
            && (s.partner_pitch() - s.pitch).abs() < 0.12 && (!host || mounted);
        if matches!(i, 12 | 14) && framing { self.coverage += dt; }
        if t == 0. || clock % 60 == 0 {
            s.report(world, role, clock, CUES[i])?;
            if host && self.paid {
                println!("DUO RIG role={role} clock={clock} cue={} item={TOOL} mounted_with_gloves={mounted}", CUES[i]);
            }
        }
        self.elapsed += dt;
        if self.elapsed < SECONDS[i] { return Ok(()); }
        if goal.is_some_and(|q| s.distance(q) > 0.30) {
            if left < -6. { return Err("missed_mark"); }
            return Ok(());
        }
        if i == 0 && (!s.parka || !s.score_ready()) { return Ok(()); }
        if i == 8 && (!framing || (host && self.mounted_s < 0.5)) { return Ok(()); }
        if !self.mark(if i == 8 { 1 } else { 20 + i as u32 })? { return Ok(()); }
        if i == 7 { s.report(world, role, clock, "earned")?; }
        if i == 8 {
            self.second_area = area;
            println!("DUO START role={role} clock={clock}");
        }
        if i == 14 {
            s.report(world, role, clock, "final")?;
            if self.coverage < 0.75 || !framing { return Err("insufficient_porch_view"); }
            if area <= self.second_area { return Err("no_confirmed_strike_progress"); }
            println!("DUO END role={role} clock={clock} gained_m2={:.10} patches_m2={:.10} porch_s={:.3}",
                area - self.start_area, area - self.second_area, self.coverage);
            self.done = true;
            return Ok(());
        }
        self.cue += 1;
        self.elapsed = 0.;
        self.waiting = 0.;
        println!("DUO TAKE role={role} clock={clock} cue={}", CUES[self.cue]);
        Ok(())
    }
}

pub(super) fn step(world: &mut World, clock: u64, host: bool) {
    world.init_resource::<Take>();
    world.resource_scope(|world, mut take: Mut<Take>| {
        if !take.done {
            if let Err(code) = take.advance(world, clock, host) {
                let role = if host { "host" } else { "guest" };
                println!("DUO BLOCK role={role} clock={clock} cue={} code={code}", CUES[take.cue]);
                take.done = true;
            }
        }
        if take.done && let Ok(Some(_)) = read(world, host) {
            queue(world, RuntimeInput { controls_enabled: true, ..default() });
        }
    });
}
