//! Autoritative 30-Hz-Fußbewegung mit tangentialer Trägheit, Luftkontrolle und
//! Sprungpuffer. Nur Wünsche werden angenommen, niemals Client-Positionen.
use crate::{
    balancing::{Balancing, JetpackSettings, MovementSettings},
    game::home_base::HomeBase,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, RadialSurface, segment_cast, support_radius, walk_support},
    },
    player::{
        controller::View,
        jetpack::{JetpackState, Jetpacks},
        jump,
    },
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
    jetpack_held: bool,
    jetpack_lease: f64,
    airborne_hold_s: f64,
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
    advance_with_support(player, held, values, radius, dt, None, None, None);
}

#[derive(Clone, Copy)]
struct TerrainMotion<'a> {
    surface: &'a dyn RadialSurface,
    step_height_m: f64,
    footprint_m: f64,
}

fn advance_with_support(
    player: &mut PlayerState,
    held: &mut Held,
    values: &MovementSettings,
    radius: f64,
    dt: f64,
    mut pack: Option<(&JetpackSettings, &mut JetpackState)>,
    base: Option<&HomeBase>,
    terrain: Option<TerrainMotion<'_>>,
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
    let old_view = view;
    let old_up = view.up;
    let raw_height = player.pose.pos.length() - radius;
    let mut old_height = raw_height.max(0.0);
    let mut old_terrain_height = 0.0;
    let mut old_support_height = 0.0;
    // The old sphere keeps its exact existing path. In a volume world
    // feet may stand below the reference radius (and above a deeper bed).
    if let Some(t) = terrain {
        let Ok(current) = walk_support(
            t.surface,
            player.pose.pos,
            old_up,
            player.motion.grounded,
            t.step_height_m,
            t.footprint_m,
            0.0,
        ) else {
            // No valid authoritative surface: don't move or let stale motion
            // tunnel into an unknown column.
            player.motion.velocity = DVec3::ZERO;
            return;
        };
        old_height = current.feet_radius_m - radius;
        old_terrain_height = current.floor_radius_m - radius;
        old_support_height = base.map_or(old_terrain_height, |b| {
            b.support_floor_on_terrain(
                old_up,
                old_up,
                old_height,
                old_terrain_height,
                old_terrain_height,
            )
        });
        if old_height < old_support_height {
            old_height = old_support_height;
        }
        if old_height > raw_height + 1e-6 {
            // A previously invalid penetration is repaired onto actual floor.
            player.motion.grounded = true;
            player.motion.vertical_m_s = 0.0;
        } else if player.motion.grounded && old_height > old_support_height + 1e-6 {
            // If ice melts while standing still, start falling at the old
            // absolute altitude; even a 1 mm lowering is real.
            player.motion.grounded = false;
        }
    }
    let was_grounded = player.motion.grounded;

    if !was_grounded && intent.enabled && held.jetpack_held && held.jetpack_lease > 0.0 {
        held.airborne_hold_s += dt;
    } else {
        held.airborne_hold_s = 0.0;
    }
    let boost = if let Some((settings, state)) = &mut pack {
        state.advance(
            settings,
            was_grounded,
            held.airborne_hold_s >= settings.zuendverzoegerung_s,
            player.motion.vertical_m_s,
            values.schwerkraft_m_pro_s2,
            dt,
        )
    } else {
        0.0
    };

    let mut wish =
        view.heading * f64::from(intent.forward) + view.right() * f64::from(intent.strafe);
    if !intent.enabled {
        wish = DVec3::ZERO;
    }
    if wish.length_squared() > 1.0 {
        wish = wish.normalize();
    }
    let boosting = boost > 0.0;
    let grounded_speed = if intent.sprint {
        values.sprinttempo_m_pro_s
    } else {
        values.gehtempo_m_pro_s
    };
    let speed = if boosting {
        pack.as_ref()
            .map_or(grounded_speed, |(j, _)| j.lufttempo_m_pro_s)
    } else {
        grounded_speed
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
    } else if boosting {
        let acceleration = pack
            .as_ref()
            .map_or(values.luft_beschleunigung_m_pro_s2, |(j, _)| {
                j.luft_beschleunigung_m_pro_s2
            });
        // Mit gehaltenem Schub ist auch das Abbremsen in der Luft steuerbar.
        approach(old_velocity, target, dt * acceleration)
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
    let mut distance = travel.length();
    let mut terrain_height = old_terrain_height;
    if let Some(dir) = travel.try_normalize() {
        let turn = DQuat::from_axis_angle(view.up.cross(dir).normalize(), distance / radius);
        let mut candidate = view;
        candidate.travel(dir, distance / radius);
        let terrain_move = terrain.map(|t| {
            walk_support(
                t.surface,
                old_up * (radius + old_height),
                candidate.up,
                was_grounded,
                t.step_height_m,
                t.footprint_m,
                distance.max(0.05),
            )
        });
        let terrain_blocked = terrain_move.as_ref().is_some_and(|result| match result {
            Ok(movement) => movement.blocked,
            Err(_) => true,
        });
        let platform_blocked = base.is_some_and(|b| {
            if terrain.is_some() {
                b.blocks_horizontal_on_terrain(
                    old_up,
                    candidate.up,
                    old_height,
                    values.augenhoehe_m + 0.15,
                    old_terrain_height,
                )
            } else {
                b.blocks_horizontal(old_up, candidate.up, old_height, values.augenhoehe_m + 0.15)
            }
        });
        if terrain_blocked || platform_blocked {
            player.motion.velocity = DVec3::ZERO;
            distance = 0.0;
        } else {
            view = candidate;
            if let Some(Ok(movement)) = terrain_move {
                terrain_height = movement.floor_radius_m - radius;
            }
            player.motion.velocity = (turn * velocity).reject_from_normalized(view.up);
        }
    } else {
        player.motion.velocity = velocity;
    }

    // Absolute Fußhöhe bleibt beim Verlassen einer Plattform erhalten. Eine
    // kleine, zur tatsächlichen Schrittstrecke passende Rampenneigung wird
    // begangen statt jeden Tick einen Scheinsprung auszulösen.
    let mut support = if terrain.is_some() {
        base.map_or(terrain_height, |b| {
            b.support_floor_on_terrain(
                old_up,
                view.up,
                old_height,
                old_terrain_height,
                terrain_height,
            )
        })
    } else {
        base.map_or(0.0, |b| b.support_floor(old_up, view.up, old_height))
    };
    let mut height = (old_height - support).max(0.0);
    if was_grounded && old_height - support > distance.max(0.05) {
        player.motion.grounded = false;
    }
    let pre_vertical_motion = player.motion;
    let pre_vertical_buffer = held.jump_buffer;
    height = jump::step_with_boost(
        height,
        &mut player.motion,
        &mut held.jump_buffer,
        dt,
        values,
        boost,
    );
    let mut absolute_height = height + support;

    // Descending while moving sideways could otherwise step through an
    // intermediate high column even if the final column is lower. Preserve
    // the old direction and integrate the same vertical step once against
    // its actual support if the diagonal path crosses the terrain early.
    if let Some(t) = terrain
        && !was_grounded
        && distance > 1e-6
        && absolute_height < old_height
        && old_height > old_terrain_height + 1e-6
    {
        let from = old_up * (radius + old_height);
        let to = view.up * (radius + absolute_height);
        let chord = from.distance(to);
        let blocked = match segment_cast(t.surface, from, to) {
            Ok(Some(hit)) => hit.distance_m < chord - 1e-5,
            Ok(None) => false,
            Err(_) => true,
        };
        if blocked {
            view = old_view;
            distance = 0.0;
            terrain_height = old_terrain_height;
            support = old_support_height;
            player.motion = pre_vertical_motion;
            player.motion.velocity = DVec3::ZERO;
            held.jump_buffer = pre_vertical_buffer;
            absolute_height = support
                + jump::step_with_boost(
                    (old_height - support).max(0.0),
                    &mut player.motion,
                    &mut held.jump_buffer,
                    dt,
                    values,
                    boost,
                );
        }
    }

    // Die Oberseite dient als Boden, die Unterseite als echte Decke.
    if let Some(limit) = base.and_then(|b| {
        if terrain.is_some() {
            b.headroom_limit_on_terrain(
                view.up,
                old_height,
                values.augenhoehe_m + 0.15,
                terrain_height,
            )
        } else {
            b.headroom_limit(view.up, old_height, values.augenhoehe_m + 0.15)
        }
    }) && absolute_height > limit
        && absolute_height > old_height
    {
        absolute_height = limit.max(support);
        player.motion.vertical_m_s = player.motion.vertical_m_s.min(0.0);
        player.motion.grounded = absolute_height <= support + 1e-8;
    }
    if player.motion.grounded {
        held.airborne_hold_s = 0.0;
        if let Some((_, state)) = &mut pack {
            state.thrust = 0.0;
        }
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
    let pos = view.up * (radius + absolute_height);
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
    mut packs: ResMut<Jetpacks>,
    base: Option<Res<HomeBase>>,
    ice: Option<Res<IceWorld>>,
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
            input.jetpack_held = false;
            input.jetpack_lease = 0.0;
            input.airborne_hold_s = 0.0;
        }
    }
    for action in &actions.0 {
        let Some(input) = held.0.get_mut(&action.player) else {
            continue;
        };
        match action.kind {
            ActionKind::Jump if input.intent.enabled => {
                input.jump_buffer = values.bewegung.sprung_puffer_s;
            }
            ActionKind::JetpackHeld(active) if input.intent.enabled || !active => {
                input.jetpack_held = active;
                input.jetpack_lease = if active { INPUT_LEASE_S } else { 0.0 };
                if !active {
                    input.airborne_hold_s = 0.0;
                }
            }
            _ => {}
        }
    }
    let surface = ice
        .as_deref()
        .and_then(IceWorld::volume)
        .map(|v| DepthSurface::new(&grid, v));
    let terrain = surface.as_ref().map(|surface| TerrainMotion {
        surface,
        step_height_m: values.homebase.step_height_m,
        footprint_m: values.homebase.collision_radius_m,
    });
    let mut changed = false;
    let mut packs_changed = false;
    let packs_state = packs.bypass_change_detection();
    for player in &mut players.bypass_change_detection().0 {
        let previous = player.clone();
        let prior_pack = packs_state.players.get(&player.id).copied();
        if !player.connected || player.vehicle.is_some() {
            if let Some(pack) = packs_state.players.get_mut(&player.id) {
                pack.thrust = 0.0;
            }
            // Sitze behalten ihre Fahrzeugpose. Abgemeldete Fußspieler bleiben
            // an der sicheren Unterstützung statt durch ein Deck zu fallen.
            if player.vehicle.is_none()
                && let Some(t) = terrain
            {
                let dir = player.pose.pos.normalize_or(DVec3::Y);
                if let Ok(actual_floor) = support_radius(t.surface, dir, 0.0) {
                    if let Some(base) = base.as_deref() {
                        base.reset_player_on_terrain(player, actual_floor);
                    } else {
                        player.reset_motion(actual_floor);
                        player.using_tool = false;
                    }
                } else {
                    player.motion.reset();
                    player.motion.grounded = false;
                    player.using_tool = false;
                }
            } else if let Some(base) = base.as_deref() {
                base.reset_player(player);
            } else {
                player.reset_motion(grid.radius());
            }
        } else {
            let input = held.0.entry(player.id).or_default();
            if input.lease <= 0.0 {
                input.intent.enabled = false;
                input.jump_buffer = 0.0;
                input.jetpack_held = false;
                input.airborne_hold_s = 0.0;
            } else {
                input.lease -= dt;
            }
            if input.jetpack_lease <= 0.0 {
                input.jetpack_held = false;
                input.airborne_hold_s = 0.0;
            } else {
                input.jetpack_lease -= dt;
            }

            // Auch ohne Eingaben muss ein Boden-/Rampenstand erhalten bleiben,
            // und die freigeschaltete Reserve langsam nachladen.
            let pack = packs_state
                .player_mut(player.id, &values.jetpack)
                .map(|p| (&values.jetpack, p));
            advance_with_support(
                player,
                input,
                &values.bewegung,
                grid.radius(),
                dt,
                pack,
                base.as_deref(),
                terrain,
            );
        }
        changed |= *player != previous;
        packs_changed |= packs_state.players.get(&player.id).copied() != prior_pack;
    }
    if changed {
        players.set_changed();
    }
    if packs_changed {
        packs.set_changed();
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
    struct FlatExcavated {
        reference_m: f64,
        floor_m: f64,
    }
    impl RadialSurface for FlatExcavated {
        fn reference_radius_m(&self) -> f64 {
            self.reference_m
        }
        fn radial_bounds(&self) -> crate::planet::surface_query::RadialBounds {
            crate::planet::surface_query::RadialBounds {
                min_m: self.floor_m,
                max_m: self.floor_m,
            }
        }
        fn sample_step_m(&self) -> f64 {
            0.01225
        }
        fn outer_radius_m(&self, _: DVec3) -> Option<f64> {
            Some(self.floor_m)
        }
    }

    #[test]
    fn actual_motion_falls_after_melt_and_jumps_from_negative_height() {
        let values = Balancing::try_load().unwrap();
        let r = 1000.0;
        let floor = r - 2.0;
        let surface = FlatExcavated {
            reference_m: r,
            floor_m: floor,
        };
        let terrain = Some(TerrainMotion {
            surface: &surface,
            step_height_m: values.homebase.step_height_m,
            footprint_m: values.homebase.collision_radius_m,
        });
        let mut p = player(DVec3::Y);
        let mut held = Held {
            intent: WalkIntent {
                look: p.pose.look,
                enabled: true,
                ..default()
            },
            ..default()
        };
        let dt = 1.0 / 30.0;
        // First tick after the actual surface below stationary feet disappears:
        // do not snap to the deep floor or keep hovering at the old radius.
        advance_with_support(
            &mut p,
            &mut held,
            &values.bewegung,
            r,
            dt,
            None,
            None,
            terrain,
        );
        assert!(!p.motion.grounded && p.pose.pos.length() < r && p.pose.pos.length() > floor + 1.0);
        for _ in 0..120 {
            advance_with_support(
                &mut p,
                &mut held,
                &values.bewegung,
                r,
                dt,
                None,
                None,
                terrain,
            );
        }
        assert!(p.motion.grounded);
        assert_eq!(p.motion.land_seq, 1);
        assert!((p.pose.pos.length() - floor).abs() < 1e-8);
        held.jump_buffer = values.bewegung.sprung_puffer_s;
        let mut highest = floor;
        for _ in 0..120 {
            advance_with_support(
                &mut p,
                &mut held,
                &values.bewegung,
                r,
                dt,
                None,
                None,
                terrain,
            );
            highest = highest.max(p.pose.pos.length());
        }
        assert_eq!(p.motion.jump_seq, 1);
        assert_eq!(p.motion.land_seq, 2);
        assert!((highest - floor - values.bewegung.sprung_hoehe_m).abs() < 0.01);
        assert!(p.motion.grounded);
        assert!((p.pose.pos.length() - floor).abs() < 1e-8);
    }

    #[test]
    fn actual_motion_stays_on_deck_above_excavated_terrain() {
        let values = Balancing::try_load().unwrap();
        let r = 1000.0;
        let grid = PlanetGrid::new(r, values.welt.hex_ziel_m2);
        let base = HomeBase::preview(&grid, &values.homebase);
        let surface = FlatExcavated {
            reference_m: r,
            floor_m: r - 2.0,
        };
        let terrain = Some(TerrainMotion {
            surface: &surface,
            step_height_m: values.homebase.step_height_m,
            footprint_m: values.homebase.collision_radius_m,
        });
        let mut p = player(base.anchor);
        p.pose = base.spawn(&grid, &Players::default(), PlayerId::HOST);
        let deck = p.pose.pos;
        let mut held = Held::default();
        for _ in 0..120 {
            advance_with_support(
                &mut p,
                &mut held,
                &values.bewegung,
                r,
                1.0 / 30.0,
                None,
                Some(&base),
                terrain,
            );
        }
        assert!(p.motion.grounded);
        assert_eq!(p.motion.land_seq, 0);
        assert!(p.pose.pos.distance(deck) < 1e-7);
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
