//! E105 headless ordinary guest progression, on actual localhost WebSocket.
//! No fixture pose, wallet, inventory, terrain or heat writes. The adapter sends
//! only normal player input intents / shop orders through the real guest Outbox.
//! This is functional CPU evidence, NOT native input, graphics, audio or two PCs.

use super::*;
use crate::{
    balancing::strata::WorldSeed,
    economy::{
        ledger::{Ledger, LedgerPlugin},
        volume::VolumeReceipt,
    },
    game::{home_base::HomeBase, round::RoundPlugin},
    input::InputPlugin,
    planet::{ice::IcePlugin, volume_round::VolumeRound},
    save::format_v4::VolumeSave,
    shop::{Inventory, PurchaseFeedback, PurchaseKind, ShopPlugin},
    tools::{breath::BreathPlugin, use_tool::travel},
    vehicles::fleet::Fleet,
};
use bevy::state::app::StatesPlugin;
use std::{
    thread,
    time::{Duration, Instant},
};

const MAX_SIM_TICKS: u64 = (65.0 * TICK_HZ) as u64;
const SEED: u64 = 42;
const FIRST_TOOL: &str = "feuerstock";

fn app() -> App {
    let mut a = App::new();
    a.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        SessionPlugin,
        InputPlugin,
        RoundPlugin,
        LedgerPlugin,
        ShopPlugin,
        IcePlugin,
        BreathPlugin,
        SyncPlugin,
    ))
    // No purchased vehicles in this ordinary starter route. The real snapshot
    // requires an empty Fleet replica; no renderer/window or UI Update is run.
    .replicate::<Fleet>("flotte")
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<StandardMaterial>>();
    a.finish();
    a.cleanup();
    a
}

fn volume(w: &World) -> &VolumeRound {
    w.resource::<IceWorld>()
        .volume()
        .expect("actual volume round")
}

fn guest_player(w: &World) -> &PlayerState {
    w.resource::<Players>()
        .get(PlayerId::GUEST)
        .expect("joined guest")
}

fn latest_receipt(w: &World) -> Option<VolumeReceipt> {
    volume(w).accounting.update(&[]).last_receipt().cloned()
}

fn ledger_bytes(w: &World) -> Vec<u8> {
    postcard::to_stdvec(w.resource::<Ledger>()).unwrap()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-8, "{a:.12} != {b:.12}");
}

fn run_tick(app: &mut App) {
    let w = app.world_mut();
    // Actual SyncPlugin menu entry points; skip visual/UI-specific Update only.
    handle_requests(w);
    guest_receive_in_menu(w);
    w.run_schedule(StateTransition);
    if is_playing(w) {
        w.resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / TICK_HZ));
        // Actual Input -> Movement -> Systems -> Tools -> Thaw -> Ledger ->
        // AfterThaw -> Output (incl. host TCP receive and guest TCP send).
        w.run_schedule(FixedUpdate);
    }
}

#[derive(Default)]
struct Observed {
    pulses: u64,
    paid_batches: u64,
    first: Option<VolumeReceipt>,
    first_paid_tick: Option<u64>,
    direct_money: f64,
    direct_volume: f64,
    buys: Vec<u32>,
}

struct Pair {
    host: App,
    guest: App,
    began: Instant,
    ready_tick: Option<u64>,
    observed: Observed,
}

impl Pair {
    fn new() -> Self {
        assert!(
            !crate::game::round::demo_requested(),
            "ordinary test forbids demo mode"
        );
        let mut host = app();
        let mut guest = app();
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata
            .unwrap()
            .freeze(WorldSeed(SEED), &values.welt)
            .unwrap();
        // The production Host menu uses exactly this fresh-round constructor
        // and localhost listener. Select a deterministic seed instead of using
        // process-wide env or random seed; no Balance fields are overwritten.
        begin_volume_session(
            host.world_mut(),
            Role::Host,
            PlayerId::HOST,
            values,
            profile,
        )
        .unwrap();
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));
        set_status(host.world_mut(), NetStatus::Waiting);
        guest
            .world_mut()
            .resource_mut::<NetRequests>()
            .0
            .push(NetRequest::Join { address, code });
        Self {
            host,
            guest,
            began: Instant::now(),
            ready_tick: None,
            observed: Observed::default(),
        }
    }

    fn tick(&self) -> u64 {
        volume(self.host.world()).simulation_tick
    }
    fn elapsed_ticks(&self) -> u64 {
        self.tick() - self.ready_tick.unwrap_or(self.tick())
    }
    fn elapsed_s(&self) -> f64 {
        self.elapsed_ticks() as f64 / TICK_HZ
    }

    fn step(&mut self, phase: &str) {
        // Bounded real time, plus a separate strict normal-rate simulation
        // budget once both peers are controllable. CPU execution is faster than
        // presentation time; no wall-clock game-speed claims are made.
        assert!(
            self.began.elapsed() < Duration::from_secs(90),
            "ordinary localhost fixture timeout: {phase}"
        );
        assert!(
            self.ready_tick.is_none() || self.elapsed_ticks() < MAX_SIM_TICKS,
            "ordinary first purchase not reached in 65 simulated seconds ({phase}); wallet={:.9}, pulses={}, paid={}, guest={:?}",
            self.host.world().resource::<Ledger>().money,
            self.observed.pulses,
            self.observed.paid_batches,
            self.guest
                .world()
                .get_resource::<Players>()
                .and_then(|p| p.get(PlayerId::GUEST))
                .map(|p| p.pose.pos)
        );
        run_tick(&mut self.host);
        let h = self.host.world();
        for hit in &h.resource::<TickHits>().0 {
            assert_eq!(
                hit.cause,
                Cause::Player(PlayerId::GUEST),
                "guest-only ordinary input; no Dev/host/automation heat"
            );
            let values = h.resource::<Balancing>();
            // Exactly the configured starter emitter, never accelerated heat.
            assert_eq!(
                hit.thermal,
                Some(crate::tools::thermal::pulse_hit(values, &volume(h).profile, "atem").unwrap())
            );
            assert_eq!(
                hit.max_area_m2,
                Some(crate::tools::breath::pulse_area_m2(
                    &values.werkzeuge["atem"]
                ))
            );
            assert!(matches!(hit.shape, HitShape::Disc { .. }));
            self.observed.pulses += 1;
        }
        let translated = h.resource::<TickVolume>();
        assert!(
            translated
                .deltas
                .iter()
                .all(|d| d.cause == Cause::Player(PlayerId::GUEST))
        );
        if let Some(receipt) = &translated.receipt {
            assert!(!translated.deltas.is_empty());
            assert!(receipt.direct_money > 0.0);
            assert_eq!(receipt.auto_money, 0.0);
            assert_eq!(receipt.bonus_money, 0.0);
            assert!(receipt.completed.is_empty());
            self.observed.direct_money += receipt.direct_money;
            self.observed.direct_volume +=
                receipt.materials.iter().map(|m| m.direct_m3).sum::<f64>();
            self.observed.paid_batches += 1;
            if self.observed.first.is_none() {
                self.observed.first = Some(receipt.clone());
                self.observed.first_paid_tick = Some(self.elapsed_ticks());
            }
        }
        for action in &h.resource::<TickActions>().0 {
            if let ActionKind::Buy { item, .. } = &action.kind {
                assert_eq!(action.player, PlayerId::GUEST);
                assert_eq!(item.key, FIRST_TOOL);
                assert_eq!(item.category, Category::Werkzeug);
                self.observed.buys.push(action.seq);
            }
        }
        run_tick(&mut self.guest);
        assert!(
            !matches!(h.resource::<NetStatus>(), NetStatus::Lost(_)),
            "host disconnected during {phase}"
        );
        assert!(
            !matches!(
                self.guest.world().resource::<NetStatus>(),
                NetStatus::Lost(_)
            ),
            "guest disconnected during {phase}"
        );
        // Real worker/socket polling, never directly moving packet bytes or
        // injecting the authoritative Inbox. No sleep interpreted as game dt.
        thread::sleep(Duration::from_millis(5));
    }

    fn until(
        &mut self,
        phase: &str,
        max_ticks: u64,
        mut done: impl FnMut(&Self) -> bool,
        mut input: impl FnMut(&mut Self),
    ) {
        let start = self.tick();
        while !done(self) {
            assert!(
                self.tick() - start < max_ticks,
                "ordinary phase timeout: {phase}"
            );
            input(self);
            self.step(phase);
        }
    }

    fn connected(&self) -> bool {
        *self.host.world().resource::<NetStatus>() == NetStatus::Connected
            && *self.guest.world().resource::<NetStatus>() == NetStatus::Connected
            && self.guest.world().resource::<NetLink>().guest.ready
            && is_playing(self.guest.world())
    }

    fn control(&mut self, forward: f32, strafe: f32, pitch_degrees: f64, active: bool) {
        let w = self.guest.world();
        let p = guest_player(w);
        let up = p.pose.pos.normalize();
        let heading = w
            .resource::<HomeBase>()
            .forward
            .reject_from_normalized(up)
            .normalize();
        let (s, c) = pitch_degrees.to_radians().sin_cos();
        let aim = heading * c + up * s;
        let from = p.pose.pos + up * w.resource::<Balancing>().bewegung.augenhoehe_m;
        let mut out = self.guest.world_mut().resource_mut::<Outbox>();
        out.push(ActionKind::Walk(WalkIntent {
            forward,
            strafe,
            sprint: false,
            look: aim,
            enabled: true,
        }));
        out.push(ActionKind::UseTool { active, from, aim });
    }

    fn open_ice(w: &World) -> bool {
        let p = guest_player(w);
        let base = w.resource::<HomeBase>();
        let outer = volume(w)
            .outer_radius(w.resource::<PlanetGrid>(), p.pose.pos.normalize())
            .unwrap();
        p.motion.grounded
            && base.local(p.pose.pos).z < base.ramp_front_z() - 1.0
            && (p.pose.pos.length() - outer).abs() < 0.15
    }
}

#[test]
fn e105_ordinary_guest_breath_earns_and_buys_first_tool_over_actual_localhost() {
    let mut pair = Pair::new();
    pair.until("real host/guest handshake", 1000, Pair::connected, |_| {});
    let ready = pair.tick();
    pair.ready_tick = Some(ready);
    let h = pair.host.world();
    let g = pair.guest.world();
    assert_eq!(*g.resource::<Role>(), Role::Guest);
    assert_eq!(g.resource::<LocalPlayer>().0, PlayerId::GUEST);
    assert_eq!(g.resource::<RoundInfo>().seed, SEED);
    assert_eq!(volume(h).profile, volume(g).profile);
    assert!(g.resource::<HomeBase>().enabled);
    let start = guest_player(g).pose.pos;
    let values = h.resource::<Balancing>();
    let initial_wallet = (values.wirtschaft.startgeld - values.werkzeuge["atem"].preis).max(0.0);
    let price = values.werkzeuge[FIRST_TOOL].preis;
    for w in [h, g] {
        let ledger = w.resource::<Ledger>();
        assert_eq!(ledger.money, initial_wallet);
        assert_eq!(ledger.earned, 0.0);
        assert!(ledger.affordability(price).is_err());
        assert_eq!(
            w.resource::<Inventory>()
                .tools
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["atem"]
        );
        assert!(w.resource::<PurchaseFeedback>().0.is_empty());
        assert_eq!(volume(w).removed_m3(), 0.0);
        assert!(volume(w).accounting.last_seq().is_none());
        assert_eq!(guest_player(w).tool, "atem");
    }
    assert_eq!(ledger_bytes(h), ledger_bytes(g));
    println!(
        "E105 ordinary fresh seed={SEED} fields={} radius={} initial_money={initial_wallet:.9} price={price:.9} join_wall_ms={}",
        h.resource::<PlanetGrid>().len(),
        h.resource::<PlanetGrid>().radius(),
        pair.began.elapsed().as_millis()
    );

    // Start from the canonical actual station spawn and go down its ramp with
    // ordinary walking wishes. Use only the guest's replicated pose for routing.
    pair.until(
        "walk from station to open ice",
        420,
        |p| Pair::open_ice(p.guest.world()),
        |p| p.control(1.0, 0.0, -10.0, false),
    );
    pair.until(
        "stop on actual ice",
        90,
        |p| {
            Pair::open_ice(p.host.world())
                && Pair::open_ice(p.guest.world())
                && guest_player(p.host.world()).motion.velocity.length() < 0.08
                && guest_player(p.guest.world()).motion.velocity.length() < 0.08
        },
        |p| p.control(0.0, 0.0, -85.0, false),
    );
    let open = guest_player(pair.guest.world()).pose.pos;
    assert!(start.distance(open) > 5.0);
    assert_eq!(pair.observed.pulses, 0);
    println!(
        "E105 ordinary walked_to_ice tick={} displacement_m={:.4}",
        pair.elapsed_ticks(),
        start.distance(open)
    );

    // Ordinary held breath using actual guest eye and look, validated by the
    // host's ray and pulse cooldown. Stay put until the FIRST real paid receipt
    // is also present on the guest (not just a local prediction).
    pair.until(
        "first actual paid guest breath",
        120,
        |p| latest_receipt(p.guest.world()).is_some(),
        |p| p.control(0.0, 0.0, -85.0, true),
    );
    let first = pair.observed.first.clone().expect("real host receipt");
    assert_eq!(first.seq, 1);
    assert_eq!(latest_receipt(pair.guest.world()), Some(first.clone()));
    assert!(first.direct_money > 0.0);
    println!(
        "E105 ordinary first_receipt_seq={} tick={} amount={:.9} direct_m3={:.9}",
        first.seq,
        pair.observed.first_paid_tick.unwrap(),
        first.direct_money,
        first.materials.iter().map(|m| m.direct_m3).sum::<f64>()
    );

    // Sweep normal slow sideways walking along fresh ice. At a lane edge turn
    // into the next row and reverse; no teleport, changed support, accelerated
    // cooldown/heat or artificial money. The cap comes from host-frozen relief.
    let mut lane = 1.0f32;
    let mut turn_at: Option<u64> = None;
    while pair
        .guest
        .world()
        .resource::<Ledger>()
        .affordability(price)
        .is_err()
    {
        let w = pair.guest.world();
        let b = w.resource::<HomeBase>();
        let q = b.local(guest_player(w).pose.pos);
        let cap = (volume(w).relief.start_radius_m() - 5.0).max(1.0);
        let side = ((cap * cap - q.z * q.z).max(0.0).sqrt() - 1.0).clamp(2.0, 10.0);
        let tick = pair.elapsed_ticks();
        let (forward, strafe) = if let Some(until) = turn_at {
            if tick < until {
                (0.32, 0.0)
            } else {
                turn_at = None;
                (0.0, lane * 0.18)
            }
        } else if (lane > 0.0 && q.x >= side) || (lane < 0.0 && q.x <= -side) {
            lane = -lane;
            turn_at = Some(tick + 20); // ordinary ~0.8m change of row, next lateral lane
            (0.32, 0.0)
        } else {
            (0.0, lane * 0.18)
        };
        pair.control(forward, strafe, -85.0, true);
        pair.step("normal breath income along fresh ice");
        if pair.elapsed_ticks().is_multiple_of(150) {
            println!(
                "E105 ordinary income tick={} guest_money={:.9} paid_batches={} pulses={} local={q:?}",
                pair.elapsed_ticks(),
                pair.guest.world().resource::<Ledger>().money,
                pair.observed.paid_batches,
                pair.observed.pulses
            );
        }
    }
    let affordable_tick = pair.elapsed_ticks();
    // Let normal stop wishes be accepted and the exact in-flight receipt reach
    // the guest BEFORE the one paid purchase; no income while buying.
    pair.until(
        "release breath and synchronize real paid wallet",
        90,
        |p| {
            let h = p.host.world();
            let g = p.guest.world();
            !guest_player(h).using_tool
                && !guest_player(g).using_tool
                && guest_player(h).motion.velocity.length() < 0.08
                && guest_player(g).motion.velocity.length() < 0.08
                && ledger_bytes(h) == ledger_bytes(g)
                && latest_receipt(h) == latest_receipt(g)
        },
        |p| p.control(0.0, 0.0, -85.0, false),
    );
    let h = pair.host.world();
    let g = pair.guest.world();
    let before = h.resource::<Ledger>().money;
    let earned = h.resource::<Ledger>().earned;
    let paid_volume = volume(h).removed_m3();
    let last = latest_receipt(h).unwrap();
    assert_eq!(latest_receipt(g), Some(last.clone()));
    assert!(earned >= price && paid_volume > 0.0);
    assert!(pair.observed.paid_batches > 1);
    close(pair.observed.direct_money, earned);
    close(pair.observed.direct_volume, paid_volume);
    close(initial_wallet + earned, before);
    let old_pulses = pair.observed.pulses;
    let item = ItemKey {
        category: Category::Werkzeug,
        key: FIRST_TOOL.into(),
    };
    let p = guest_player(g);
    let up = p.pose.pos.normalize();
    let ahead = p.pose.look.reject_from_normalized(up).normalize();
    let radius = g.resource::<PlanetGrid>().radius();
    let at = travel(
        up,
        ahead,
        g.resource::<Balancing>().bewegung.interaktion_m,
        radius,
    ) * radius;
    // This is the same normal Buy action generated by the actual mobile Shop.
    // No local UI widget is fabricated in a headless test.
    pair.guest
        .world_mut()
        .resource_mut::<Outbox>()
        .push(ActionKind::Buy {
            item: item.clone(),
            at,
        });
    pair.until(
        "one accepted guest shop order replicated",
        90,
        |p| {
            [p.host.world(), p.guest.world()].iter().all(|w| {
                w.resource::<Inventory>().tools.contains(FIRST_TOOL)
                    && guest_player(w).tool == FIRST_TOOL
                    && w.resource::<PurchaseFeedback>()
                        .0
                        .contains_key(&PlayerId::GUEST)
            })
        },
        |_| {},
    );
    let bought_tick = pair.elapsed_ticks();
    let h = pair.host.world();
    let g = pair.guest.world();
    let receipt = &h.resource::<PurchaseFeedback>().0[&PlayerId::GUEST];
    assert_eq!(
        receipt,
        &g.resource::<PurchaseFeedback>().0[&PlayerId::GUEST]
    );
    assert!(receipt.reason.is_none());
    assert_eq!(receipt.kind, PurchaseKind::Buy(item));
    assert_eq!(pair.observed.buys, vec![receipt.seq]);
    assert_eq!(pair.observed.pulses, old_pulses);
    assert_eq!(ledger_bytes(h), ledger_bytes(g));
    for w in [h, g] {
        assert_eq!(w.resource::<Ledger>().earned, earned);
        close(w.resource::<Ledger>().money, (before - price).max(0.0));
        assert_eq!(w.resource::<Ledger>().completed, 0);
        assert_eq!(
            w.resource::<Inventory>()
                .tools
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["atem", FIRST_TOOL]
        );
        assert_eq!(guest_player(w).tool, FIRST_TOOL);
        assert_eq!(
            w.resource::<Players>().get(PlayerId::HOST).unwrap().tool,
            "atem"
        );
        assert_eq!(latest_receipt(w), Some(last.clone()));
        assert_eq!(volume(w).removed_m3(), paid_volume);
        volume(w)
            .accounting
            .validate(w.resource::<Ledger>(), w.resource::<PlanetGrid>().len())
            .unwrap();
        volume(w)
            .accounting
            .validate_wallet(w.resource::<Ledger>(), w.resource::<Balancing>())
            .unwrap();
    }
    // Compare exact canonical stored patches incl. residual heat and paid fields
    // on actual peers, NOT just equal displayed totals. Idle heartbeat ticks may
    // differ, so compare the persisted material/profile/account state separately.
    let snapshot = |w: &World| {
        let v = volume(w);
        VolumeSave::from_excavation(&v.profile, &v.excavation, &v.accounting, v.simulation_tick)
            .unwrap()
    };
    let hv = snapshot(h);
    let gv = snapshot(g);
    assert_eq!(hv.profile, gv.profile);
    assert_eq!(hv.fields, gv.fields);
    assert_eq!(hv.tiles, gv.tiles);
    assert_eq!(hv.accounting, gv.accounting);
    assert!(bought_tick <= MAX_SIM_TICKS);
    println!(
        "E105 ORDINARY HEADLESS PASS seed={SEED} first_paid_tick={} affordable_tick={affordable_tick} bought_tick={bought_tick} simulated_s={:.3} wall_s={:.3} pulses={} paid_batches={} earned={earned:.9} before={before:.9} price={price:.9} balance={:.9} removed_m3={paid_volume:.9} receipt_seq={} order_seq={} local_tcp=true exact_profile_tiles_receipt_wallet=true no_test_money=true guest_input_only=true",
        pair.observed.first_paid_tick.unwrap(),
        pair.elapsed_s(),
        pair.began.elapsed().as_secs_f64(),
        pair.observed.pulses,
        pair.observed.paid_batches,
        h.resource::<Ledger>().money,
        last.seq,
        receipt.seq
    );
}
