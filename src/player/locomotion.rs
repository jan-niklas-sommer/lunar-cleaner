//! Autoritative 30-Hz-Fußbewegung mit tangentialer Trägheit, Luftkontrolle und
//! Sprungpuffer. Nur Wünsche werden angenommen, niemals Client-Positionen.
use crate::{
    balancing::{Balancing, MovementSettings},
    planet::grid::PlanetGrid,
    player::{controller::View, jump},
    session::{PlayerState, Players, TickActions, types::*},
};
use bevy::{
    math::{DQuat, DVec3},
    prelude::*,
};
use std::collections::BTreeMap;

/// Dauerwünsche ohne frisches Netzpaket nicht endlos ausführen.
const INPUT_LEASE_S: f64 = 0.35;

#[derive(Default)]
struct Held {
    intent: WalkIntent,
    lease: f64,
    jump_buffer: f64,
    stride_m: f64,
}

#[derive(Resource, Default)]
pub struct WalkInputs(BTreeMap<PlayerId, Held>);
impl WalkInputs {
    pub fn remove(&mut self, player: PlayerId) {
        self.0.remove(&player);
    }
}

fn checked(mut intent: WalkIntent) -> Option<WalkIntent> {
    if !intent.forward.is_finite() || !intent.strafe.is_finite() || !intent.look.is_finite() {
        return None;
    }
    intent.forward = intent.forward.clamp(-1.0, 1.0);
    intent.strafe = intent.strafe.clamp(-1.0, 1.0);
    if intent.enabled {
        intent.look = intent.look.try_normalize()?;
    }
    Some(intent)
}

fn approach(current: DVec3, target: DVec3, max_delta: f64) -> DVec3 {
    let diff = target - current;
    let length = diff.length();
    if length <= max_delta || length < 1e-10 {
        target
    } else {
        current + diff * (max_delta / length)
    }
}

/// Ein gemeinsamer, deterministischer Bewegungsschritt für beliebige Kugelorte.
fn advance(
    player: &mut PlayerState,
    held: &mut Held,
    values: &MovementSettings,
    radius: f64,
    dt: f64,
) {
    let intent = held.intent;
    let mut view = View::new(
        player.pose.pos,
        if intent.enabled {
            intent.look
        } else {
            player.pose.look
        },
        DVec3::ZERO,
    );
    let was_grounded = player.motion.grounded;
    let mut wish =
        view.heading * f64::from(intent.forward) + view.right() * f64::from(intent.strafe);
    if !intent.enabled {
        wish = DVec3::ZERO;
    }
    if wish.length_squared() > 1.0 {
        wish = wish.normalize();
    }
    let speed = if intent.sprint {
        values.sprinttempo_m_pro_s
    } else {
        values.gehtempo_m_pro_s
    };
    let old_velocity = player.motion.velocity.reject_from_normalized(view.up);
    let target = wish * speed;
    let velocity = if was_grounded {
        approach(
            old_velocity,
            target,
            dt * if wish.length_squared() < 1e-9 {
                values.boden_bremse_m_pro_s2
            } else {
                values.boden_beschleunigung_m_pro_s2
            },
        )
    } else if wish.length_squared() > 1e-9 {
        approach(
            old_velocity,
            target,
            dt * values.luft_beschleunigung_m_pro_s2,
        )
    } else {
        old_velocity // Absprungimpuls bleibt ohne neue Steuerung erhalten.
    };
    let travel = (old_velocity + velocity) * (0.5 * dt);
    let distance = travel.length();
    let mut height = if player.motion.grounded {
        0.0
    } else {
        (player.pose.pos.length() - radius).max(0.0)
    };
    height = jump::step(
        height,
        &mut player.motion,
        &mut held.jump_buffer,
        dt,
        values,
    );
    if let Some(dir) = travel.try_normalize() {
        let turn = DQuat::from_axis_angle(view.up.cross(dir).normalize(), distance / radius);
        view.travel(dir, distance / radius);
        player.motion.velocity = (turn * velocity).reject_from_normalized(view.up);
    } else {
        player.motion.velocity = velocity;
    }
    player.motion.sprinting = player.motion.grounded
        && intent.enabled
        && intent.sprint
        && player.motion.velocity.length() > values.gehtempo_m_pro_s * 0.9;
    if was_grounded && player.motion.grounded {
        held.stride_m += distance;
        let spacing = if player.motion.sprinting {
            values.sprint_schrittweite_m
        } else {
            values.schrittweite_m
        };
        if held.stride_m >= spacing {
            let count = (held.stride_m / spacing).floor() as u32;
            held.stride_m -= f64::from(count) * spacing;
            player.motion.step_seq = player.motion.step_seq.wrapping_add(count);
        }
    } else {
        held.stride_m = 0.0;
    }
    let pos = view.up * (radius + height);
    let look = view.look();
    // Rein numerisches Renormierungsrauschen im Stillstand nicht replizieren.
    if player.pose.pos.distance_squared(pos) > 1e-18 {
        player.pose.pos = pos;
    }
    if player.pose.look.distance_squared(look) > 1e-18 {
        player.pose.look = look;
    }
}

/// SessionPlugin führt diesen Schritt nach dem Einlesen der Actions und vor
/// den Werkzeugen aus. Gäste simulieren nie autoritative Physik.
pub fn host_step(
    grid: Res<PlanetGrid>,
    values: Res<Balancing>,
    time: Res<Time>,
    actions: Res<TickActions>,
    mut players: ResMut<Players>,
    mut held: ResMut<WalkInputs>,
) {
    let dt = time.delta_secs_f64().clamp(0.0, 0.1);
    if dt <= 0.0 {
        return;
    }
    held.0.retain(|id, _| {
        players
            .get(*id)
            .is_some_and(|p| p.connected && p.vehicle.is_none())
    });
    for action in &actions.0 {
        if action.kind == ActionKind::Jump {
            continue;
        }
        let ActionKind::Walk(intent) = action.kind else {
            continue;
        };
        if !players
            .get(action.player)
            .is_some_and(|p| p.connected && p.vehicle.is_none())
        {
            continue;
        }
        let Some(intent) = checked(intent) else {
            continue;
        };
        let input = held.0.entry(action.player).or_default();
        input.intent = intent;
        input.lease = INPUT_LEASE_S;
        if !intent.enabled {
            input.jump_buffer = 0.0;
        }
    }
    for action in &actions.0 {
        if action.kind == ActionKind::Jump {
            if let Some(input) = held.0.get_mut(&action.player).filter(|i| i.intent.enabled) {
                input.jump_buffer = values.bewegung.sprung_puffer_s;
            }
        }
    }
    let mut changed = false;
    for player in &mut players.bypass_change_detection().0 {
        let previous = player.clone();
        if !player.connected || player.vehicle.is_some() {
            player.reset_motion(grid.radius());
        } else {
            let input = held.0.entry(player.id).or_default();
            if input.lease <= 0.0 {
                input.intent.enabled = false;
                input.jump_buffer = 0.0;
            } else {
                input.lease -= dt;
            }
            if input.intent.enabled
                || !player.motion.grounded
                || player.motion.velocity.length_squared() > 1e-16
                || input.jump_buffer > 0.0
            {
                advance(player, input, &values.bewegung, grid.radius(), dt);
            } else if player.motion.sprinting
                || player.motion.vertical_m_s != 0.0
                || (player.pose.pos.length() - grid.radius()).abs() > 1e-8
            {
                player.reset_motion(grid.radius());
            }
        }
        changed |= *player != previous;
    }
    if changed {
        players.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn player(dir: DVec3) -> PlayerState {
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: dir * 1000.0,
                look: dir.any_orthonormal_vector(),
            },
        );
        players.0.remove(0)
    }
    #[test]
    fn kugelsprung_landung_diagonale_und_impuls() {
        let values = Balancing::try_load().unwrap().bewegung;
        for up in [DVec3::Y, DVec3::NEG_Y, DVec3::Z] {
            let mut p = player(up);
            let mut held = Held {
                intent: WalkIntent {
                    forward: 1.0,
                    strafe: 1.0,
                    sprint: true,
                    look: p.pose.look,
                    enabled: true,
                },
                ..default()
            };
            for _ in 0..60 {
                advance(&mut p, &mut held, &values, 1000.0, 1.0 / 30.0);
            }
            assert!((p.motion.velocity.length() - values.sprinttempo_m_pro_s).abs() < 1e-6);
            held.jump_buffer = values.sprung_puffer_s;
            let mut max_height: f64 = 0.0;
            for step in 0..90 {
                advance(&mut p, &mut held, &values, 1000.0, 1.0 / 30.0);
                if step == 0 {
                    held.intent.forward = 0.0;
                    held.intent.strafe = 0.0;
                }
                max_height = max_height.max(p.pose.pos.length() - 1000.0);
            }
            assert!((max_height - values.sprung_hoehe_m).abs() < 0.01);
            assert!(p.motion.grounded);
            assert_eq!(p.motion.jump_seq, 1);
            assert_eq!(p.motion.land_seq, 1);
            assert!((p.pose.pos.length() - 1000.0).abs() < 1e-8);
            assert!(p.motion.land_speed_m_s > 0.0);
        }
    }
    #[test]
    fn kurz_vor_landung_gepufferter_tastendruck() {
        let values = Balancing::try_load().unwrap().bewegung;
        let mut p = player(DVec3::Y);
        let mut held = Held {
            intent: WalkIntent {
                look: p.pose.look,
                enabled: true,
                ..default()
            },
            jump_buffer: values.sprung_puffer_s,
            ..default()
        };
        advance(&mut p, &mut held, &values, 1000.0, 1.0 / 30.0);
        let mut queued = false;
        for _ in 0..45 {
            if !queued
                && !p.motion.grounded
                && p.motion.vertical_m_s < 0.0
                && p.pose.pos.length() - 1000.0 < 0.12
            {
                held.jump_buffer = values.sprung_puffer_s;
                queued = true;
            }
            advance(&mut p, &mut held, &values, 1000.0, 1.0 / 30.0);
            if p.motion.jump_seq == 2 {
                return;
            }
        }
        panic!("gepufferter Sprung nicht ausgelöst");
    }

    #[test]
    fn host_verwirft_fremde_position_und_nichtendliche_achsen() {
        use crate::session::{GameState, Inbox, Role, SessionPlugin, begin_session};
        use bevy::state::app::StatesPlugin;
        use std::time::Duration;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin));
        app.finish();
        app.cleanup();
        let values = Balancing::try_load().unwrap();
        let radius = values.welt.radius_m as f64;
        begin_session(app.world_mut(), Role::Host, PlayerId::HOST, values, 1);
        let spawn = PlayerPose {
            pos: DVec3::Y * radius,
            look: DVec3::Z,
        };
        app.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::GUEST, spawn);
        app.world_mut()
            .insert_resource(State::new(GameState::Playing));
        let actions = [
            ActionKind::Pose(PlayerPose {
                pos: DVec3::X * (radius + 500.0),
                look: DVec3::Z,
            }),
            ActionKind::Walk(WalkIntent {
                look: DVec3::Z,
                forward: f32::NAN,
                strafe: 0.0,
                sprint: true,
                enabled: true,
            }),
            ActionKind::Jump,
        ];
        for (i, kind) in actions.into_iter().enumerate() {
            app.world_mut().resource_mut::<Inbox>().0.push(Action {
                player: PlayerId::GUEST,
                seq: i as u32 + 1,
                kind,
            });
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 30.0));
        app.world_mut().run_schedule(FixedUpdate);
        let p = app
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap();
        assert!(p.pose.pos.distance(spawn.pos) < 1e-8);
        assert!(p.motion.grounded);
        assert_eq!(p.motion.jump_seq, 0);
    }

    #[test]
    fn sprung_und_landung_ueber_verschiedene_zeitaufloesungen() {
        let values = Balancing::try_load().unwrap().bewegung;
        let mut heights = Vec::new();
        for rate in [30.0, 60.0, 144.0] {
            let dt = 1.0 / rate;
            let mut motion = MotionState::default();
            let mut height = 0.0;
            let mut max_height: f64 = 0.0;
            let mut buffer = values.sprung_puffer_s;
            let mut elapsed = 0.0;
            loop {
                height = jump::step(height, &mut motion, &mut buffer, dt, &values);
                max_height = max_height.max(height);
                elapsed += dt;
                if motion.grounded {
                    break;
                }
                assert!(elapsed < 2.0);
            }
            assert_eq!(motion.jump_seq, 1);
            assert_eq!(motion.land_seq, 1);
            assert_eq!(height, 0.0);
            assert!(
                (elapsed
                    - 2.0 * (2.0 * values.sprung_hoehe_m / values.schwerkraft_m_pro_s2).sqrt())
                .abs()
                    <= dt + 1e-9
            );
            heights.push(max_height);
        }
        assert!(
            heights
                .iter()
                .all(|h| (h - values.sprung_hoehe_m).abs() < 0.002)
        );
    }

    #[test]
    fn reichweite_beim_sprung_nutzt_fusshoehe() {
        let values = Balancing::try_load().unwrap();
        let radius = values.welt.radius_m as f64;
        let mut p = player(DVec3::Y);
        p.pose.pos = DVec3::Y * (radius + 0.9);
        p.aim_from = p.pose.pos + DVec3::Y * values.bewegung.augenhoehe_m;
        p.aim = DVec3::NEG_Y;
        let target = crate::tools::use_tool::ground_target(&p, &values, radius).unwrap();
        assert!((target.distance_m - 0.9).abs() < 1e-8);
        assert!(target.distance_m > values.werkzeuge["atem"].reichweite_m);
    }
}
