//! Opt-in E120 continuation of the actual E191 pair after both reconnects.
//! Existing first-minute native route only: no credit/pose/thermal mutation,
//! no artificial receipts or purchase authority, no private invite capture.
use super::*;
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    planet::grid::PlanetGrid,
    session::types::Category,
    shop::{Inventory, PurchaseFeedback, PurchaseKind, ShopOrigin},
};
use bevy::{
    input::mouse::{MouseButtonInput, MouseMotion},
    math::DVec3,
    window::{CursorGrabMode, CursorOptions},
};

const ITEM: &str = "shop:tool:feuerstock";
const PRE_DE: &[Label] = &[
    Label {
        text: "MISSION / MOBILER KATALOG",
        key: None,
    },
    Label {
        text: "TEAMKONTO",
        key: None,
    },
    Label {
        text: "Einmal kaufen, beide dürfen es benutzen. Wechseln mit Mausrad oder 1-9.",
        key: None,
    },
];
const PRE_EN: &[Label] = &[
    Label {
        text: "MISSION / MOBILE CATALOGUE",
        key: None,
    },
    Label {
        text: "TEAM ACCOUNT",
        key: None,
    },
    Label {
        text: "Buy once, both players can use it. Switch with mouse wheel or 1-9.",
        key: None,
    },
];
const POST_DE: &[Label] = &[
    Label {
        text: "MISSION / MOBILER KATALOG",
        key: None,
    },
    Label {
        text: "Feuerstein und Stahl",
        key: None,
    },
    Label {
        text: "Ausrüsten",
        key: Some(ITEM),
    },
];
const POST_EN: &[Label] = &[
    Label {
        text: "MISSION / MOBILE CATALOGUE",
        key: None,
    },
    Label {
        text: "Flint and steel",
        key: None,
    },
    Label {
        text: "Equipped",
        key: None,
    },
    Label {
        text: "Confirmed: Flint and steel",
        key: None,
    },
];
#[derive(Default)]
pub(super) struct LocalePurchase {
    on_ice: bool,
    aimed: bool,
    held: bool,
    walking: Option<(KeyCode, Instant, DVec3)>,
    lane_right: bool,
    rearm_pending: bool,
    last_press: Option<Instant>,
    settle: Option<Instant>,
    last_income: f64,
    last_pulse: Option<Instant>,
    affordable: Option<Instant>,
    receipt: Option<String>,
    matched: bool,
}
impl LocalePurchase {
    pub(super) fn complete(&self) -> bool {
        self.matched && self.receipt.is_some()
    }
    pub(super) fn receipt_lines(&self, peer: Peer) -> String {
        let language = if peer == Peer::Host { "de" } else { "en" };
        format!(
            "locale_purchase=true\nlocal_purchase_language={language}\nactual_purchase_actor=guest\nactual_purchase_item=feuerstock\nordinary_income_and_paid_purchase=true\nlocale_purchase_fingerprint={}\nlocale_long_labels_and_owned_state=true\n",
            self.receipt.as_deref().expect("matched real receipts")
        )
    }
}
fn movement(code: KeyCode) -> Key {
    Key::Character(
        match code {
            KeyCode::KeyA => "a",
            KeyCode::KeyD => "d",
            KeyCode::KeyS => "s",
            _ => "w",
        }
        .into(),
    )
}
fn move_key(world: &mut World, w: Entity, code: KeyCode, state: ButtonState) {
    key(world, w, code, movement(code), state, None);
}
fn mouse(world: &mut World, w: Entity, state: ButtonState) {
    world.write_message(MouseButtonInput {
        button: MouseButton::Left,
        state,
        window: w,
    });
}
fn guest_idle(world: &World) -> bool {
    world
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .is_some_and(|p| !p.using_tool && p.motion.velocity.length() < 0.05)
}
fn affordable(world: &World) -> bool {
    let ledger = world.resource::<Ledger>();
    let bag = world.resource::<Inventory>();
    let price = world.resource::<Balancing>().werkzeuge["feuerstock"].preis;
    !ledger.sandbox_unlimited()
        && price.is_finite()
        && price > 0.0
        && ledger.earned > 0.0
        && ledger.money + 1e-8 >= price
        && bag.tools.len() == 1
        && bag.tools.contains("atem")
        && world
            .resource::<IceWorld>()
            .volume()
            .is_some_and(|v| v.removed_m3() > 0.0)
        && world
            .resource::<PurchaseFeedback>()
            .0
            .get(&PlayerId::GUEST)
            .is_none()
}
/// Same native starter-ramp walk, ordinary first-minute action and lateral
/// rows as review_ui.rs (E105). Every result is observed from real resources;
/// no Outbox calls, state writes, heat injection or telemetry editing.
fn earn_first_purchase(
    world: &mut World,
    r: &Review,
    p: &mut LocalePurchase,
    w: Entity,
) -> Result<bool, &'static str> {
    let ledger = world.resource::<Ledger>();
    if ledger.sandbox_unlimited() {
        return Err("locale proof cannot use unlimited money");
    }
    let Some(actor) = world.resource::<Players>().get(PlayerId::GUEST).cloned() else {
        return Ok(false);
    };
    if actor.tool != "atem" || actor.vehicle.is_some() {
        return Err("locale proof requires ordinary fresh player with starter equipment");
    }
    let balance = ledger.money;
    let can_buy = affordable(world);
    let native_play = *world.resource::<InputMode>() == InputMode::Play
        && world.get::<Window>(w).is_some_and(|window| window.focused)
        && world
            .get::<CursorOptions>(w)
            .is_some_and(|cursor| cursor.grab_mode != CursorGrabMode::None);
    if can_buy && p.affordable.is_none() {
        if let Some((code, _, _)) = p.walking.take() {
            move_key(world, w, code, ButtonState::Released);
        }
        mouse(world, w, ButtonState::Released);
        p.held = false;
        p.rearm_pending = false;
        p.affordable = Some(Instant::now());
        info!("E120 locale pair earned ordinary first purchase; native input released");
    }
    if let Some(t) = p.affordable {
        return Ok(can_buy && guest_idle(world) && t.elapsed() > Duration::from_millis(800));
    }
    if !native_play {
        // Do not pretend focus was present. A real lost focus cancels the held
        // route and may recover only once the actual capture is restored.
        if let Some((code, _, _)) = p.walking.take() {
            move_key(world, w, code, ButtonState::Released);
        }
        if p.held {
            mouse(world, w, ButtonState::Released);
            p.held = false;
            p.rearm_pending = false;
        }
        return Ok(false);
    }
    if !p.on_ice {
        let base = world.resource::<HomeBase>();
        let q = base.local(actor.pose.pos);
        let open = actor.motion.grounded
            && q.z < base.ramp_front_z() - 1.0
            && world
                .resource::<IceWorld>()
                .volume()
                .and_then(|v| {
                    v.outer_radius(world.resource::<PlanetGrid>(), actor.pose.pos.normalize())
                })
                .is_some_and(|radius| (actor.pose.pos.length() - radius).abs() < 0.15);
        if open {
            if let Some((code, _, _)) = p.walking.take() {
                move_key(world, w, code, ButtonState::Released);
            }
            p.on_ice = true;
            p.settle = Some(Instant::now());
        } else if p.walking.is_none() && r.age() > Duration::from_millis(500) {
            move_key(world, w, KeyCode::KeyW, ButtonState::Pressed);
            p.walking = Some((KeyCode::KeyW, Instant::now(), actor.pose.pos));
        }
        return Ok(false);
    }
    if !p.aimed && actor.motion.velocity.length() < 0.08 {
        // Identical downward native mouse motion already in the E105 test.
        let pitch = actor
            .pose
            .look
            .normalize()
            .dot(actor.pose.pos.normalize())
            .clamp(-1., 1.)
            .asin();
        let intended = -85.0_f64.to_radians();
        let delta = (pitch - intended)
            / (crate::player::controller::SENSITIVITY
                * world.resource::<Preferences>().mouse_sensitivity as f64);
        world.write_message(MouseMotion {
            delta: Vec2::new(0.0, delta as f32),
        });
        p.aimed = true;
        p.settle = Some(Instant::now());
        return Ok(false);
    }
    if !p.aimed {
        return Ok(false);
    }
    if !p.held
        && p.settle
            .is_some_and(|t| t.elapsed() > Duration::from_millis(250))
    {
        mouse(world, w, ButtonState::Pressed);
        p.held = true;
        p.last_press = Some(Instant::now());
        p.last_pulse = Some(Instant::now());
        p.last_income = balance;
    }
    if !p.held {
        return Ok(false);
    }
    let actual_held = world
        .resource::<ButtonInput<MouseButton>>()
        .pressed(MouseButton::Left);
    let retry = p
        .last_press
        .is_none_or(|t| t.elapsed() > Duration::from_millis(600));
    if p.rearm_pending {
        mouse(world, w, ButtonState::Pressed);
        p.rearm_pending = false;
        p.last_press = Some(Instant::now());
    } else if retry && (!actual_held || !actor.using_tool) {
        if actual_held {
            mouse(world, w, ButtonState::Released);
            p.rearm_pending = true;
        } else {
            mouse(world, w, ButtonState::Pressed);
            p.last_press = Some(Instant::now());
        }
    }
    let earned = balance > p.last_income + 1e-8;
    if earned {
        p.last_income = balance;
        p.last_pulse = Some(Instant::now());
    }
    if let Some((code, t, start)) = p.walking {
        if t.elapsed() > Duration::from_millis(800) || actor.pose.pos.distance(start) >= 0.65 {
            move_key(world, w, code, ButtonState::Released);
            p.walking = None;
            p.settle = Some(Instant::now());
        }
    } else if (earned
        || p.last_pulse
            .is_some_and(|t| t.elapsed() > Duration::from_millis(1650)))
        && p.settle
            .is_none_or(|t| t.elapsed() > Duration::from_millis(200))
    {
        let base = world.resource::<HomeBase>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("actual first-minute volume missing")?;
        let q = base.local(actor.pose.pos);
        let cap = (v.relief.start_radius_m() - 4.0).max(0.5);
        let side = ((cap * cap - q.z * q.z).max(0.).sqrt() - 1.0).clamp(0.5, 10.0);
        let code = if actor
            .pose
            .pos
            .normalize()
            .distance(v.relief.start_direction())
            * base.radius_m
            >= cap
        {
            if q.x.abs() > 3.0 {
                if q.x > 0. {
                    KeyCode::KeyA
                } else {
                    KeyCode::KeyD
                }
            } else {
                KeyCode::KeyS
            }
        } else if (p.lane_right && q.x >= side) || (!p.lane_right && q.x <= -side) {
            p.lane_right = !p.lane_right;
            KeyCode::KeyW
        } else if p.lane_right {
            KeyCode::KeyD
        } else {
            KeyCode::KeyA
        };
        move_key(world, w, code, ButtonState::Pressed);
        p.walking = Some((code, Instant::now(), actor.pose.pos));
        p.last_pulse = Some(Instant::now());
    }
    Ok(false)
}
fn open_catalogue(world: &mut World, r: &mut Review, w: Entity) {
    if *world.resource::<InputMode>() == InputMode::Play {
        press(world, r, w, KeyCode::KeyB, Key::Character("b".into()), None);
        r.next(27);
    }
}
fn catalogue(world: &World) -> bool {
    *world.resource::<InputMode>() == InputMode::Shop
        && *world.resource::<ShopOrigin>() == ShopOrigin::Mobile
}
fn fingerprint(world: &World, r: &Review) -> Result<Option<String>, &'static str> {
    let bag = world.resource::<Inventory>();
    let feedback = world.resource::<PurchaseFeedback>();
    let Some(order) = feedback.0.get(&PlayerId::GUEST) else {
        return Ok(None);
    };
    if order.seq == 0
        || order.reason.is_some()
        || !matches!(&order.kind,PurchaseKind::Buy(item)if item.category==Category::Werkzeug&&item.key=="feuerstock")
    {
        return Err("actual guest receipt is rejected or not the exact ordinary item");
    }
    if !bag.tools.contains("feuerstock") {
        return Ok(None);
    }
    let ledger = world.resource::<Ledger>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual purchased volume missing")?;
    let price = world.resource::<Balancing>().werkzeuge["feuerstock"].preis;
    let Some(seq) = volume.accounting.last_seq() else {
        return Ok(None);
    };
    let invite = r.invite.as_ref().ok_or("actual pair invite absent")?;
    let initial = f64::from_bits(invite.wallet_bits);
    let removed = volume.removed_m3();
    if !guest_idle(world)
        || !world
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .is_some_and(|actor| actor.tool == "feuerstock")
    {
        return Ok(None);
    }
    if ledger.sandbox_unlimited()
        || bag.tools.len() != 2
        || !bag.tools.contains("atem")
        || ledger.completed != 0
        || !ledger.earned.is_finite()
        || ledger.earned <= 0.
        || !removed.is_finite()
        || removed <= 0.
        || !price.is_finite()
        || price <= 0.
        || (ledger.money - (initial + ledger.earned - price)).abs() > 1e-8
        || !ledger.money.is_finite()
        || ledger.money < 0.0
    {
        // A guest may receive separate authoritative resource updates on this frame.
        // Require the coherent real receipt, debit, stock and earned amount before proof.
        return Ok(None);
    }
    if world.resource::<RoundInfo>().seed != invite.seed || volume.profile.seed.0 != invite.seed {
        return Err("shared purchased round changed");
    }
    Ok(Some(format!(
        "{}|{}|{}|{:016x}|{:016x}|{:016x}|{:016x}",
        invite.seed,
        seq,
        order.seq,
        ledger.money.to_bits(),
        ledger.earned.to_bits(),
        removed.to_bits(),
        price.to_bits()
    )))
}
fn guard(world: &World, r: &Review) -> Result<(), &'static str> {
    if !connected(world, r.peer) || world.resource::<Ledger>().sandbox_unlimited() {
        return Err("ordinary locale pair disconnected or unlimited");
    }
    if r.peer == Peer::Host {
        if world.resource::<Preferences>() != &r.baseline
            || !r.original_disk()
            || Some(world.resource::<SnapshotEpoch>().0) != r.host_epoch
        {
            return Err("host local prefs/epoch changed in the locale continuation");
        }
    } else if r.epochs.len() != 3
        || r.epochs.last().copied() != Some(world.resource::<SnapshotEpoch>().0)
        || !persisted(world, r)
        || world.resource::<Preferences>().language != LocalLanguage::En
    {
        return Err("guest EN prefs/epoch did not persist across actual reconnect");
    }
    Ok(())
}
fn publish_receipt(r: &Review, name: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let dest = r.exchange.join(name);
    let pending = r.exchange.join(format!("{name}.pending"));
    if !absent(&dest) {
        return Err("actual locale receipt already published");
    }
    create_file(&pending, bytes)?;
    fs::rename(&pending, &dest).map_err(|_| "could not publish actual locale receipt")
}
fn run(
    world: &mut World,
    r: &mut Review,
    w: Entity,
    p: &mut LocalePurchase,
) -> Result<bool, &'static str> {
    let host = r.peer == Peer::Host;
    // As in the original pair, the host may actually exit immediately after
    // both exact fingerprints were accepted. Preserve, never fabricate, the
    // already-proven guest result on that intentional final teardown.
    if !(r.step == 31 && !host && p.complete()) {
        guard(world, r)?;
    }
    match r.step {
        25 if !host => {
            if saw(r, "host-locale-ready") {
                require_round(world, r)?;
                action(world, r, w, "menu:Resume", 26);
            }
        }
        26 => {
            let ready = if host {
                saw(r, "guest-locale-affordable") && affordable(world) && guest_idle(world)
            } else {
                earn_first_purchase(world, r, p, w)?
            };
            if ready {
                if !host && !saw(r, "guest-locale-affordable") {
                    mark(r, "guest-locale-affordable")?;
                }
                open_catalogue(world, r, w);
            }
        }
        27 => {
            if catalogue(world)
                && affordable(world)
                && photo(
                    world,
                    r,
                    if host {
                        "host-locale-before.png"
                    } else {
                        "guest-locale-before.png"
                    },
                    if host { PRE_DE } else { PRE_EN },
                    false,
                )?
            {
                mark(
                    r,
                    if host {
                        "host-locale-catalogue-ready"
                    } else {
                        "guest-locale-catalogue-ready"
                    },
                )?;
                r.next(28);
            }
        }
        28 => {
            if !catalogue(world) {
                return Err("actual mobile catalogue closed before purchase");
            }
            if host {
                if fingerprint(world, r)?.is_some() {
                    r.next(29);
                }
            } else if saw(r, "host-locale-catalogue-ready") && affordable(world) {
                // The existing ordinary catalogue observer produces the exact
                // ActionKind and token. No direct activate/receipt injection.
                action(world, r, w, ITEM, 29);
            }
        }
        29 => {
            if !catalogue(world) {
                return Err("actual mobile catalogue closed before receipt");
            }
            if fingerprint(world, r)?.is_some() {
                if host && arm(world, r, ITEM).is_none() {
                    return Ok(false);
                }
                if photo(
                    world,
                    r,
                    if host {
                        "host-locale-after.png"
                    } else {
                        "guest-locale-after.png"
                    },
                    if host { POST_DE } else { POST_EN },
                    false,
                )? {
                    let Some(receipt) = fingerprint(world, r)? else {
                        return Err("real receipt disappeared after visible proof");
                    };
                    publish_receipt(
                        r,
                        if host {
                            "host-locale-receipt"
                        } else {
                            "guest-locale-receipt"
                        },
                        receipt.as_bytes(),
                    )?;
                    p.receipt = Some(receipt);
                    r.next(30);
                }
            }
        }
        30 => {
            let own = p.receipt.as_ref().ok_or("missing actual local receipt")?;
            if fingerprint(world, r)?.as_ref() != Some(own) {
                return Err("actual paid purchase changed after screenshot");
            }
            let other = r.exchange.join(if host {
                "guest-locale-receipt"
            } else {
                "host-locale-receipt"
            });
            if let Some(other) = read_small(&other, 256) {
                if other != own.as_bytes() {
                    return Err("actual same guest receipt/ledger/volume differing between peers");
                }
                p.matched = true;
                if host {
                    if saw(r, "guest-locale-finished") {
                        mark(r, "host-locale-finished")?;
                        return Ok(true);
                    }
                } else {
                    mark(r, "guest-locale-finished")?;
                    r.next(31);
                }
            }
        }
        31 if !host => {
            if saw(r, "host-locale-finished") {
                if !p.complete() || !persisted(world, r) || r.epochs.len() != 3 {
                    return Err("actual guest matched receipt/prefs proof missing before exit");
                }
                return Ok(true);
            }
        }
        _ => return Err("bad E120 locale proof stage"),
    }
    Ok(false)
}
pub(super) fn frame(world: &mut World, r: &mut Review, w: Entity) -> Result<(), &'static str> {
    let mut p = r
        .locale_purchase
        .take()
        .ok_or("missing explicit locale proof mode")?;
    let result = run(world, r, w, &mut p);
    r.locale_purchase = Some(p);
    if result? {
        finish(
            world,
            r,
            true,
            "actual E191 reconnects + native ordinary paid guest purchase, Host DE / Guest EN",
        );
    }
    Ok(())
}
