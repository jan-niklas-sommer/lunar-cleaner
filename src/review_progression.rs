//! E111 opt-in continuation of the real first-minute route until the first
//! universally effective Flame-family hand tool is acquired. Only ordinary
//! key/mouse input, verified native shop receipt/state and actual income.
//! No world, player, resource, inventory or wallet writes.
use super::{FirstMinuteScene, movement_key};
use crate::{balancing::Balancing, input::InputMode, menu::widgets::WidgetKey};
use bevy::{
    input::{
        ButtonState,
        keyboard::Key,
        mouse::{MouseButtonInput, MouseMotion},
    },
    input_focus::{FocusCause, InputFocus},
    math::DVec3,
    prelude::*,
    window::CursorGrabMode,
};
use std::{path::Path, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    WaitFirst,
    Closing,
    FreshRow,
    Earn,
    OpenShop,
    Purchase,
    Done,
    Failed,
}

pub(super) struct ProgressionRoute {
    phase: Phase,
    started: Option<Instant>,
    phase_at: Instant,
    started_money: f64,
    started_earned: f64,
    started_volume: f64,
    started_completed: u32,
    price: f64,
    move_key: Option<KeyCode>,
    lane_right: bool,
    row_start: Option<DVec3>,
    row_direction: KeyCode,
    press_at: Option<Instant>,
    rearm: bool,
    last_log: Option<Instant>,
    last_income: f64,
    saw_spark: bool,
    saw_actual_income: bool,
    affordable: Option<Instant>,
    clicked: Option<Instant>,
    done_at: Option<Instant>,
    final_money: f64,
    final_earned: f64,
    final_volume: f64,
}
impl ProgressionRoute {
    fn new() -> Self {
        Self {
            phase: Phase::WaitFirst,
            started: None,
            phase_at: Instant::now(),
            started_money: 0.,
            started_earned: 0.,
            started_volume: 0.,
            started_completed: 0,
            price: 0.,
            move_key: None,
            lane_right: true,
            row_start: None,
            row_direction: KeyCode::KeyW,
            press_at: None,
            rearm: false,
            last_log: None,
            last_income: 0.,
            saw_spark: false,
            saw_actual_income: false,
            affordable: None,
            clicked: None,
            done_at: None,
            final_money: 0.,
            final_earned: 0.,
            final_volume: 0.,
        }
    }
    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.phase_at = Instant::now();
    }
    fn fail(&mut self, detail: &str) {
        warn!("REVIEW E111 native progression FAILED: {detail}");
        self.enter(Phase::Failed);
    }
    pub(super) fn done(&self) -> bool {
        self.phase == Phase::Done
    }
    pub(super) fn terminal(&self) -> bool {
        self.phase == Phase::Failed
            || self
                .done_at
                .is_some_and(|t| t.elapsed().as_secs_f64() > 0.8)
    }
    pub(super) fn report(&self) {
        info!(
            "REVIEW E111 native progression summary pass={} phase={:?} first_balance={:.8} first_earned={:.8} final_balance={:.8} final_earned={:.8} increased_m3={:.9} price={:.8} actual_spark={} actual_income={}",
            self.done(),
            self.phase,
            self.started_money,
            self.started_earned,
            self.final_money,
            self.final_earned,
            self.final_volume - self.started_volume,
            self.price,
            self.saw_spark,
            self.saw_actual_income
        );
    }
}

/// Same guard as the established native route, with a separate explicitly
/// tagged disposable profile. This is safe even if a normal review is active.
pub(super) fn make(case: &str, capture: &Path) -> Option<ProgressionRoute> {
    if case != "first-minute" || std::env::var("EISPLANET_REVIEW_E111_FLAME").as_deref() != Ok("1")
    {
        return None;
    }
    let mut r = ProgressionRoute::new();
    let isolated = (|| {
        let parent = capture.parent()?.canonicalize().ok()?;
        let expected = parent.join("userdata").canonicalize().ok()?;
        let local = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)?
            .canonicalize()
            .ok()?;
        let tag = std::fs::read_to_string(expected.join("E111-ISOLATED-REVIEW")).ok()?;
        Some(local == expected && tag.trim() == "E111 native isolated progression")
    })() == Some(true);
    if !isolated
        || !crate::session::volume_requested()
        || std::env::var("EISPLANET_REVIEW_E155_GATE").as_deref() == Ok("1")
        || std::env::args().any(|a| {
            matches!(
                a.as_str(),
                "--solo" | "--load-save" | "--save-and-exit" | "--host" | "--join" | "--demo"
            )
        })
    {
        r.fail("requires explicitly fresh isolated volume review through native Solo menu, no concurrent gate or existing save");
    }
    Some(r)
}
fn click(mouse: &mut MessageWriter<MouseButtonInput>, window: Entity, state: ButtonState) {
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state,
        window,
    });
}
fn change_move(
    r: &mut ProgressionRoute,
    next: Option<KeyCode>,
    key: &mut impl FnMut(KeyCode, Key, ButtonState),
) {
    if r.move_key == next {
        return;
    }
    if let Some(old) = r.move_key.take() {
        key(old, movement_key(old), ButtonState::Released);
    }
    if let Some(new) = next {
        key(new, movement_key(new), ButtonState::Pressed);
        r.move_key = Some(new);
    }
}
fn release(
    r: &mut ProgressionRoute,
    key: &mut impl FnMut(KeyCode, Key, ButtonState),
    mouse: &mut MessageWriter<MouseButtonInput>,
    window: Entity,
) {
    change_move(r, None, key);
    click(mouse, window, ButtonState::Released);
    r.press_at = None;
    r.rearm = false;
}
fn shop_key(key: &mut impl FnMut(KeyCode, Key, ButtonState), state: ButtonState) {
    key(KeyCode::KeyB, Key::Character("b".into()), state);
}
fn lane_half_width(cap: f64, z: f64) -> f64 {
    ((cap * cap - z * z).max(0.).sqrt() - 1.0).clamp(0.5, 10.0)
}
fn fresh_row_key(cap: f64, q: DVec3, ramp: f64) -> KeyCode {
    // Home-relative forward normally points away from the ramp; recover
    // inward when close to the frozen starter edge. No direct pose assignment.
    if q.z < -(cap - 3.0) && q.z < ramp - 4.0 {
        KeyCode::KeyS
    } else {
        KeyCode::KeyW
    }
}
fn wallet_matches(initial: f64, earned_since: f64, price: f64, final_money: f64) -> bool {
    (initial + earned_since - price - final_money).abs() <= 1e-6
}

/// Runs after the untouched normal first-tool native route verifies its paid
/// purchase. Returns input events only. Camera heading remains from that route;
/// real walking, held Spark and shop focus/Enter use the existing bindings.
#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    r: &mut ProgressionRoute,
    bought_at: Instant,
    scene: &FirstMinuteScene,
    mode: InputMode,
    values: &Balancing,
    window: Entity,
    focus: &mut InputFocus,
    widgets: &Query<(Entity, &WidgetKey)>,
    key: &mut impl FnMut(KeyCode, Key, ButtonState),
    mouse: &mut MessageWriter<MouseButtonInput>,
    motion: &mut MessageWriter<MouseMotion>,
) {
    if matches!(r.phase, Phase::Done | Phase::Failed) {
        release(r, key, mouse, window);
        key(KeyCode::Enter, Key::Enter, ButtonState::Released);
        shop_key(key, ButtonState::Released);
        return;
    }
    let Some(actor) = scene.players.get(scene.local.0) else {
        return;
    };
    let Some(volume) = scene.ice.as_ref().and_then(|i| i.volume()) else {
        r.fail("no actual volume world");
        return;
    };
    let focused = scene.window_state.single().is_ok_and(|(w, _)| w.focused);
    let native_play = mode == InputMode::Play
        && scene
            .window_state
            .single()
            .is_ok_and(|(w, c)| w.focused && c.grab_mode != CursorGrabMode::None);
    if r.started.is_some_and(|at| at.elapsed().as_secs() > 110) {
        release(r, key, mouse, window);
        r.fail("actual second tool purchase did not complete in 110s after first");
        return;
    }
    if r.phase == Phase::WaitFirst {
        if !focused || bought_at.elapsed().as_secs_f64() < 0.85 {
            return;
        }
        if !scene.stock.tools.contains("feuerstock")
            || scene.stock.tools.contains("feuerzeug")
            || actor.tool != "feuerstock"
            || actor.vehicle.is_some()
        {
            r.fail("first normal paid Spark not equipped, or Flame already unlocked");
            return;
        }
        r.started = Some(bought_at);
        r.started_money = scene.ledger.money;
        r.last_income = scene.ledger.money;
        r.started_earned = scene.ledger.earned;
        r.started_volume = volume.removed_m3();
        r.started_completed = scene.ledger.completed;
        r.price = values.werkzeuge["feuerzeug"].preis;
        if r.started_money + 1e-8 >= r.price {
            r.fail("second tool already affordable; not a fresh earned progression");
            return;
        }
        info!(
            "REVIEW E111 native Flame start from actual first buy balance={:.8} earned={:.8} m3={:.9} requested_price={:.8}",
            r.started_money, r.started_earned, r.started_volume, r.price
        );
        key(KeyCode::Enter, Key::Enter, ButtonState::Released);
        if mode == InputMode::Shop {
            shop_key(key, ButtonState::Pressed);
        }
        r.enter(Phase::Closing);
        return;
    }
    if r.phase == Phase::Closing {
        shop_key(key, ButtonState::Released);
        if native_play && r.phase_at.elapsed().as_secs_f64() > 0.4 {
            let pitch = actor
                .pose
                .look
                .normalize()
                .dot(actor.pose.pos.normalize())
                .clamp(-1., 1.)
                .asin();
            let desired = -85.0_f64.to_radians();
            let sensitivity =
                crate::player::controller::SENSITIVITY * scene.prefs.mouse_sensitivity as f64;
            motion.write(MouseMotion {
                delta: Vec2::new(0., ((pitch - desired) / sensitivity) as f32),
            });
            r.row_start = Some(actor.pose.pos);
            r.row_direction = fresh_row_key(
                (volume.relief.start_radius_m() - 4.).max(1.),
                scene.base.local(actor.pose.pos),
                scene.base.ramp_front_z(),
            );
            r.enter(Phase::FreshRow);
        } else if focused
            && mode == InputMode::Shop
            && r.phase_at.elapsed().as_secs_f64() > 0.65
            && !scene.keyboard.pressed(KeyCode::KeyB)
        {
            shop_key(key, ButtonState::Pressed);
            r.phase_at = Instant::now();
        }
        return;
    }
    if matches!(r.phase, Phase::FreshRow | Phase::Earn) {
        if !native_play || !actor.motion.grounded || actor.vehicle.is_some() {
            release(r, key, mouse, window);
            return;
        }
        if actor.tool != "feuerstock" {
            release(r, key, mouse, window);
            r.fail("actual held tool changed unexpectedly before Flame purchase");
            return;
        }
        if let Some(code) = r.move_key {
            if !scene.keyboard.pressed(code) {
                r.move_key = None;
            }
        }
        let cap = (volume.relief.start_radius_m() - 4.).max(1.);
        let q = scene.base.local(actor.pose.pos);
        let chord = actor
            .pose
            .pos
            .normalize()
            .distance(volume.relief.start_direction())
            * scene.base.radius_m;
        // The first normal route mined a nearby strip. Shift to a fresh row
        // before continuous Spark so the measured income is from new cells.
        if r.phase == Phase::FreshRow {
            let start = *r.row_start.get_or_insert(actor.pose.pos);
            let fresh =
                actor.pose.pos.distance(start) >= 1.0 || r.phase_at.elapsed().as_secs_f64() > 1.8;
            if fresh {
                change_move(r, None, key);
                r.row_start = None;
                r.lane_right = q.x < 0.;
                r.enter(Phase::Earn);
                info!("REVIEW E111 native new Spark row reached chord_m={chord:.3}");
            } else {
                change_move(r, Some(r.row_direction), key);
            }
            return;
        }
        r.saw_spark |= actor.using_tool;
        if scene.ledger.money > r.last_income + 1e-8 {
            r.last_income = scene.ledger.money;
            r.saw_actual_income = true;
        }
        if scene.ledger.completed != r.started_completed {
            release(r, key, mouse, window);
            r.fail("unexpected field bonus during ordinary first-tool progression");
            return;
        }
        if scene.ledger.money + 1e-8 >= r.price {
            release(r, key, mouse, window);
            r.affordable = Some(Instant::now());
            if !r.saw_spark
                || !r.saw_actual_income
                || volume.removed_m3() <= r.started_volume
                || scene.ledger.earned <= r.started_earned
            {
                r.fail("second tool not financed by actual Spark work");
                return;
            }
            info!(
                "REVIEW E111 native Flame affordable after_first_s={:.3} money={:.8} new_earned={:.8} new_m3={:.9}",
                bought_at.elapsed().as_secs_f64(),
                scene.ledger.money,
                scene.ledger.earned - r.started_earned,
                volume.removed_m3() - r.started_volume
            );
            r.enter(Phase::OpenShop);
            return;
        }
        // Real input re-arms after focus loss; never synthesize focus.
        let retry = r.press_at.is_none_or(|t| t.elapsed().as_secs_f64() > 0.55);
        if r.rearm || !scene.held.pressed(MouseButton::Left) {
            click(mouse, window, ButtonState::Pressed);
            r.rearm = false;
            r.press_at = Some(Instant::now());
        } else if retry && !actor.using_tool {
            click(mouse, window, ButtonState::Released);
            r.rearm = true;
        }
        let side = lane_half_width(cap, q.z);
        let target = if chord >= cap - 0.25 {
            // Recover toward interior and remember new row only after reaching it.
            r.row_start = None;
            if q.x.abs() > 2. {
                if q.x > 0. {
                    KeyCode::KeyA
                } else {
                    KeyCode::KeyD
                }
            } else {
                KeyCode::KeyS
            }
        } else if q.z >= scene.base.ramp_front_z() - 1.25 {
            r.row_start = None;
            KeyCode::KeyW
        } else if let Some(start) = r.row_start {
            if actor.pose.pos.distance(start) >= 0.8 {
                r.row_start = None;
                if r.lane_right {
                    KeyCode::KeyD
                } else {
                    KeyCode::KeyA
                }
            } else {
                r.row_direction
            }
        } else if (r.lane_right && q.x >= side) || (!r.lane_right && q.x <= -side) {
            r.lane_right = !r.lane_right;
            r.row_direction = fresh_row_key(cap, q, scene.base.ramp_front_z());
            r.row_start = Some(actor.pose.pos);
            r.row_direction
        } else if r.lane_right {
            KeyCode::KeyD
        } else {
            KeyCode::KeyA
        };
        change_move(r, Some(target), key);
        if r.last_log.is_none_or(|t| t.elapsed().as_secs_f64() > 2.0) {
            info!(
                "REVIEW E111 native Spark after_first_s={:.3} active={} balance={:.8} new_m3={:.9} chord_m={chord:.2} move={:?}",
                bought_at.elapsed().as_secs_f64(),
                actor.using_tool,
                scene.ledger.money,
                volume.removed_m3() - r.started_volume,
                r.move_key
            );
            r.last_log = Some(Instant::now());
        }
        return;
    }
    if r.phase == Phase::OpenShop {
        release(r, key, mouse, window);
        if !focused {
            return;
        }
        if mode == InputMode::Shop {
            shop_key(key, ButtonState::Released);
            r.enter(Phase::Purchase);
            return;
        }
        if mode == InputMode::Play
            && r.phase_at.elapsed().as_secs_f64() > 0.3
            && !scene.keyboard.pressed(KeyCode::KeyB)
        {
            shop_key(key, ButtonState::Pressed);
            r.phase_at = Instant::now();
        } else if scene.keyboard.pressed(KeyCode::KeyB) {
            shop_key(key, ButtonState::Released);
        }
        return;
    }
    if r.phase == Phase::Purchase {
        if !focused || mode != InputMode::Shop {
            return;
        }
        if scene.stock.tools.contains("feuerzeug") {
            r.final_money = scene.ledger.money;
            r.final_earned = scene.ledger.earned;
            r.final_volume = volume.removed_m3();
            if actor.tool != "feuerzeug"
                || !wallet_matches(
                    r.started_money,
                    r.final_earned - r.started_earned,
                    r.price,
                    r.final_money,
                )
                || r.final_volume <= r.started_volume
                || r.final_earned <= r.started_earned
                || !r.saw_spark
                || !r.saw_actual_income
            {
                r.fail("actual second purchase mismatch in equipped state, wallet or E101 receipt");
                return;
            }
            info!(
                "REVIEW E111 native Flame purchased from ordinary income after_first_s={:.3} total_new_earned={:.8} new_m3={:.9} paid={:.8} balance={:.8}",
                bought_at.elapsed().as_secs_f64(),
                r.final_earned - r.started_earned,
                r.final_volume - r.started_volume,
                r.price,
                r.final_money
            );
            key(KeyCode::Enter, Key::Enter, ButtonState::Released);
            r.done_at = Some(Instant::now());
            r.enter(Phase::Done);
            return;
        }
        if r.clicked.is_some_and(|t| t.elapsed().as_secs_f64() > 0.1) {
            key(KeyCode::Enter, Key::Enter, ButtonState::Released);
        }
        if r.clicked.is_none_or(|t| t.elapsed().as_secs_f64() > 1.4) {
            if let Some((entity, _)) = widgets.iter().find(|(_, k)| k.0 == "shop:tool:feuerzeug") {
                focus.set(entity, FocusCause::Navigated);
                key(KeyCode::Enter, Key::Enter, ButtonState::Pressed);
                r.clicked = Some(Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_progression_wallet_rejects_seed_money_and_duplicate_payment() {
        assert!(wallet_matches(0.00225, 2.4, 2.4, 0.00225));
        assert!(!wallet_matches(0.00225, 2.4, 2.4, 2.40225));
        assert!(!wallet_matches(0.00225, 2.4, 2.4, -2.39775));
        assert_eq!(
            fresh_row_key(36., DVec3::new(0., 0., -35.), -16.),
            KeyCode::KeyS
        );
        assert_eq!(
            fresh_row_key(36., DVec3::new(0., 0., -18.), -16.),
            KeyCode::KeyW
        );
        assert!(lane_half_width(36., -35.) < 10.);
    }
}
