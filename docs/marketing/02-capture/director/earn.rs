//! E311. Isolated film controls. No extra simulation, wallet, world or renderer.
use crate::*;
mod walk;
mod road;
mod drive;
mod jobs;
mod yard;
mod robots;
mod sweep;
use crate::cozy_menu::{Action, FieldState, ForestBookAccess, ForestBookIntent, Page};
use bevy::{ui::InteractionDisabled, ui_widgets::Activate};

#[derive(Clone, Copy, Debug)]
struct Read {
    at: DVec3,
    heading: DVec3,
    pitch: f64,
    grounded: bool,
    area: f64,
    balance: f64,
    spent: f64,
    tool: usize,
    frame: u64,
    seconds: f64,
    source: u64,
    timing: &'static str,
}

fn read(world: &World, clock: u64, mode: &str) -> Option<Read> {
    let p = world.get_resource::<NativeSessionPlay>()?;
    let b = &p.bridge;
    let e = b.economy()?;
    if e.sandbox() || b.role() != SessionRole::Solo || b.fault().is_some() || p.fatal_visual
        || b.station_solo_pending() || !p.history_ready || !p.snow_ready {
        return None;
    }
    let m = b.runtime().movement();
    // Compact tool-only Solo deliberately has no Extended world clock. Keep
    // its actual application frame and Bevy time explicitly distinguished.
    let (frame, seconds, timing) = if let Some(t) = b.confirmed_world_time() {
        (t.confirmed_frame, (t.phase_tick as f64 + f64::from_bits(t.carry_bits))
            / f64::from(global_world_time::WORLD_TICK_HZ), "confirmed_world")
    } else if mode == "earn" && b.compact_tool_only_profile().is_some()
        && b.extended_world_identity().is_none()
        && !world.contains_resource::<global_extended_owner::ExtendedSessionOwner>() {
        (clock, world.resource::<Time>().elapsed_secs_f64(), "bevy_app")
    } else { return None };
    Some(Read {
        at: m.direction(), heading: m.heading(), pitch: m.pitch(), grounded: m.grounded(),
        area: e.area(), balance: e.balance(), spent: e.persistence_terms().2,
        tool: e.selected_index(), source: b.source_sequence()?, frame, seconds, timing,
    })
}

fn press(world: &mut World, action: Action) -> bool {
    if !world.get_resource::<ForestBookAccess>().is_some_and(|a| !a.busy)
        || !world.get_resource::<FieldState>().is_some_and(|s| !s.is_hidden()) {
        return false;
    }
    let mut buttons = world.query_filtered::<(Entity, &Action), Without<InteractionDisabled>>();
    let mut rows = buttons.iter(world).filter(|(_, key)| **key == action);
    let Some((entity, _)) = rows.next() else { return false };
    if rows.next().is_some() { return false; }
    world.trigger(Activate { entity });
    true
}

fn printed(world: &mut World, wanted: &str) -> bool {
    world.query::<&Text>().iter(world).any(|line| line.0 == wanted)
}

// Offer the usual local control frame once. Never replace a menu transaction,
// a seat, a paused frame, the engine delta or any remote player's controls.
fn input(world: &mut World, movement: MovementInput, heat_held: bool) {
    if !world.resource::<FieldState>().is_hidden()
        || world.get_resource::<fleet::Fleet>().is_some_and(|f| f.seated() || f.garage_open()) {
        return;
    }
    let mut p = world.resource_mut::<NativeSessionPlay>();
    if let Some((frame, _)) = p.queued.as_mut()
        && !frame.simulation_paused && !frame.local.shop_open && frame.local.shop.is_none() {
        frame.local = RuntimeInput { movement, heat_held, controls_enabled: true, ..default() };
    }
}

fn yaw_to(r: Read, to: DVec3) -> f64 {
    let flat = tangent(to, r.at);
    r.heading.cross(flat).dot(-r.at).atan2(r.heading.dot(flat))
}

#[derive(Clone, Copy, Debug)]
struct Order { index: usize, price: f64, before: Read, reviewed: bool, submitted: bool }

#[derive(Resource)]
struct Director {
    mode: String,
    limit: usize,
    target: f64,
    order: Option<Order>,
    wait: f64,
    report: f64,
    review: f64,
    walk: walk::Walk,
    road: Option<road::Road>,
    drive: drive::Drive,
    robots: robots::Robots,
    sweep: Option<sweep::Sweep>,
    fleet_limit: usize,
    done: bool,
}

impl Director {
    fn new(world: &World, mode: &str, r: Read) -> Self {
        let e = world.resource::<NativeSessionPlay>().bridge.economy().unwrap();
        let sweep = match std::env::var("FILM_EARN_SHOT").as_deref() {
            Ok("sweep") if mode=="earn" => Some(sweep::Sweep::default()),
            Err(_) => None,
            _ => panic!("FILM_EARN_SHOT=sweep requires mode earn"),
        };
        // A sweep of a continued game defaults to its currently equipped
        // hand tool. Purchases before the sweep require an explicit limit.
        let limit_arg = std::env::var("FILM_BUY_LIMIT").ok()
            .or_else(||sweep.is_some().then(||String::from("0")));
        let limit = limit_arg.as_deref().map_or(9, |v| v.parse::<usize>().ok()
            .or_else(|| e.tools().iter().position(|t| t.id == v))
            .filter(|&n| n <= 9).expect("FILM_BUY_LIMIT needs a tool index 0..9 or its id"));
        let target = std::env::var("FILM_EARN_TARGET").ok().map_or(
            if limit_arg.is_some() { 0. } else { 20_001. }, |v| v.parse::<f64>().ok()
                .filter(|n| n.is_finite() && *n >= 0.).expect("invalid FILM_EARN_TARGET"));
        println!("EARN TIME timing={} sample_s={:.6} frame={}",r.timing,r.seconds,r.frame);
        println!("EARN BEGIN mode={mode} limit={limit} target={target} frame={} source={} tool={} m2={:.8} spent={:.8} balance={:.8}",
            r.frame, r.source, r.tool, r.area, r.spent, r.balance);
        Self { mode: mode.into(), limit, target, order: None, wait: 0., report: 0.,
            review: std::env::var("FILM_REVIEW_S").ok().map_or(0.82, |v|
                v.parse::<f64>().ok().filter(|n| n.is_finite() && *n>=0.0).expect("invalid FILM_REVIEW_S")),
            walk: default(), road: road::Road::selected(mode), drive: default(), robots: default(), sweep,
            fleet_limit: std::env::var("FILM_FLEET_LIMIT").ok().and_then(|v| v.parse::<usize>().ok())
                .filter(|n| (1..=5).contains(n)).unwrap_or(3),
            done:false }
    }

    fn shop(&mut self, world: &mut World, clock: u64, r: Read, order: Order) {
        let book = world.resource::<FieldState>();
        if book.is_hidden() || world.resource::<ForestBookAccess>().busy { return; }
        let page = book.page;
        let e = world.resource::<NativeSessionPlay>().bridge.economy().unwrap();
        let t = &e.tools()[order.index];
        let id = t.id.clone();
        if order.submitted {
            if page != Page::Pause { return; }
            let debit = r.spent - order.before.spent;
            if !e.is_owned(order.index) || r.tool != order.index
                || (debit-order.price).abs() > 1e-7 {
                println!("EARN BLOCK purchase_unconfirmed clock={clock} id={id} delta={debit:.8} selected={}",r.tool);
                self.done = true;
                return;
            }
            if press(world, Action::Resume) {
                println!("EARN PURCHASE clock={clock} frame={} source={} sim={:.6} id={id} index={} paid={debit:.8} spent={:.8} before={:.8} after={:.8} area_before={:.8} area_after={:.8} owned=true selected=true",
                    r.frame, r.source, r.seconds, order.index, r.spent, order.before.balance,
                    r.balance, order.before.area, r.area);
                self.order = None;
                self.wait = 0.15;
                self.walk.reset();
            }
            return;
        }
        if page == Page::Pause {
            if press(world, Action::Shelf) { self.wait = 0.2; }
            return;
        }
        if page != Page::Shop { return; }
        let catalog = &world.resource::<cozy_menu::BookData>().catalog;
        let Some(item) = catalog.iter().find(|item| item.id == id) else { return };
        if !item.available { return; }
        let title = native_language::selected(world).equipment_name(&item.id, &item.name);
        let price = item.price_label.clone();
        if printed(world, &title) && printed(world, &price) {
            if !order.reviewed {
                self.order = Some(Order { reviewed: true, ..order });
                self.wait = self.review;
                println!("EARN REVIEW clock={clock} id={id} price={:.8} balance={:.8}",order.price,r.balance);
                return;
            }
            if press(world, Action::Order) {
                self.order = Some(Order { submitted: true, ..order });
                self.wait = self.review.max(0.3);
                println!("EARN ORDER clock={clock} id={id} price={:.8} balance={:.8}",order.price,r.balance);
            }
        } else if press(world, Action::Browse) {
            self.wait = 0.16;
        }
    }

    fn earn(&mut self, world: &mut World, clock: u64, r: Read, dt: f64) {
        if let Some(order) = self.order { self.shop(world, clock, r, order); return; }
        if !world.resource::<FieldState>().is_hidden() { return; }
        let play = world.resource::<NativeSessionPlay>();
        let e = play.bridge.economy().unwrap();
        if let Some(index) = (1..=self.limit).find(|&index| !e.is_owned(index)) {
            let item = &e.tools()[index];
            if item.supported && r.balance >= item.price {
                println!("EARN OPEN clock={clock} frame={} sim={:.5} next={} balance={:.8} area={:.8}",
                    r.frame,r.seconds,item.id,r.balance,r.area);
                self.order = Some(Order { index, price: item.price, before: r, reviewed: false, submitted: false });
                world.write_message(ForestBookIntent::Pause);
                self.wait = 0.18;
                return;
            }
        } else if r.balance >= self.target {
            if let Some(sweep)=self.sweep.as_mut() && !sweep.tick(world,clock,r,dt) { return; }
            self.done = true;
            println!("EARN HOLD clock={clock} frame={} source={} sim={:.6} tool={} m2={:.8} spent={:.8} balance={:.8}",
                r.frame,r.source,r.seconds,r.tool,r.area,r.spent,r.balance);
            return;
        }
        if let Some(road)=self.road.as_mut() {
            road.tick(world,clock,r,dt);
        } else {
            self.walk.earn(world,r,dt);
        }
    }
}

pub(super) fn step(world: &mut World, clock: u64, mode: &str) {
    let dt = world.resource::<Time>().delta_secs_f64().min(0.20);
    if world.contains_resource::<Director>() {
        world.resource_scope(|world, mut state: Mut<Director>| state.drive.release(world,dt));
    }
    let Some(r) = read(world, clock, mode) else {
        if clock%300==0 && let Some(p) = world.get_resource::<NativeSessionPlay>() {
            let b=&p.bridge;
            println!("EARN WAIT clock={clock} world_time={} compact={} history={} snow={} sandbox={:?} fault={}",
                b.confirmed_world_time().is_some(),b.compact_tool_only_profile().is_some(),
                p.history_ready,p.snow_ready,b.economy().map(|e|e.sandbox()),b.fault().is_some());
        }
        return;
    };
    if dt <= 0. || !world.contains_resource::<FieldState>() { return; }
    if !world.get_resource::<Director>().is_some_and(|state| state.mode == mode) {
        let director = Director::new(world, mode, r);
        world.insert_resource(director);
    }
    world.resource_scope(|world, mut state: Mut<Director>| {
        if state.done { return; }
        if r.seconds >= state.report {
            println!("EARN STATE clock={clock} frame={} sim={:.6} source={} tool={} m2={:.8} spent={:.8} balance={:.8} page={:?} hidden={} order={:?}",
                r.frame,r.seconds,r.source,r.tool,r.area,r.spent,r.balance,
                world.resource::<FieldState>().page,world.resource::<FieldState>().is_hidden(),
                state.order.map(|o|(o.index,o.submitted)));
            if let Some(size) = world.resource::<NativeSessionPlay>().bridge.surface().and_then(|f| f.compact_storage()) {
                println!("EARN STORAGE clock={clock} clear_runs={} clear_tiles={} mixed_tiles={} mixed_bytes={}",
                    size.clear_runs,size.clear_tiles,size.mixed_tiles,size.mixed_bytes);
            }
            state.report = r.seconds + 5.;
        }
        state.wait -= dt;
        if state.wait > 0. { return; }
        let state = &mut *state;
        match mode {
            "earn" => state.earn(world,clock,r,dt),
            "robots" => state.robots.tick(world,clock,r,dt,&mut state.walk),
            "fleet" => state.drive.tick(world,clock,r,dt,&mut state.walk,state.fleet_limit),
            _ => {}
        }
    });
}
